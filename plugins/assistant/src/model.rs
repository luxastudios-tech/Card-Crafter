//! Running the language model, on this computer only.

use llama_cpp_2::context::params::LlamaContextParams;
use llama_cpp_2::context::session::{LlamaStateSeqFlags, SeqState};
use llama_cpp_2::context::LlamaContext;
use llama_cpp_2::llama_backend::LlamaBackend;
use llama_cpp_2::llama_batch::LlamaBatch;
use llama_cpp_2::model::params::LlamaModelParams;
use llama_cpp_2::model::LlamaModel;
use llama_cpp_2::sampling::LlamaSampler;
use llama_cpp_2::token::LlamaToken;
use std::num::NonZeroU32;
use std::path::Path;

const CONTEXT: u32 = 4096;
const BATCH: usize = 512;
/// The longest answer, in tokens.
const ANSWER: usize = 900;

pub struct Model {
    backend: LlamaBackend,
    model: LlamaModel,
}

/// A conversation that always starts with the same instructions. They are
/// read once; every question goes on from there.
pub struct Session<'a> {
    of: &'a Model,
    ctx: LlamaContext<'a>,
    instructions: String,
    start: Option<(SeqState, usize)>,
}

fn words(e: impl std::fmt::Display) -> String {
    format!("the language model stopped: {e}")
}

impl Model {
    pub fn load(path: &Path) -> Result<Self, String> {
        let mut backend = LlamaBackend::init().map_err(words)?;
        backend.void_logs();
        let model = LlamaModel::load_from_file(&backend, path, &LlamaModelParams::default())
            .map_err(|e| format!("the language model could not be opened: {e}"))?;
        Ok(Model { backend, model })
    }

    pub fn session(&self) -> Result<Session<'_>, String> {
        let threads = std::thread::available_parallelism().map_or(4, |n| n.get());
        // Hyperthreads do not help, and with every core taken the threads
        // wait for each other whenever anything else runs.
        let threads = match threads {
            0..=2 => threads,
            3..=4 => threads - 1,
            _ => (threads / 2).max(4),
        } as i32;
        let params = LlamaContextParams::default()
            .with_n_ctx(NonZeroU32::new(CONTEXT))
            .with_n_batch(BATCH as u32)
            .with_n_threads(threads)
            .with_n_threads_batch(threads);
        let ctx = self
            .model
            .new_context(&self.backend, params)
            .map_err(|_| "there is not enough free memory for the language model".to_string())?;
        Ok(Session {
            of: self,
            ctx,
            instructions: String::new(),
            start: None,
        })
    }
}

impl Session<'_> {
    /// Read tokens from position `at`, stopping when `go` says so.
    fn read(
        &mut self,
        tokens: &[LlamaToken],
        at: usize,
        go: &mut dyn FnMut() -> bool,
    ) -> Result<(), String> {
        let mut done = 0;
        for chunk in tokens.chunks(BATCH) {
            if !go() {
                return Err("cancelled".into());
            }
            let mut b = LlamaBatch::new(BATCH, 1);
            for (i, t) in chunk.iter().enumerate() {
                let last = done + i + 1 == tokens.len();
                b.add(*t, (at + done + i) as i32, &[0], last)
                    .map_err(words)?;
            }
            self.ctx.decode(&mut b).map_err(words)?;
            done += chunk.len();
        }
        Ok(())
    }

    /// Answer a question in the form of `grammar`. `go` is called for every
    /// word; returning false cancels.
    pub fn answer(
        &mut self,
        instructions: &str,
        question: &str,
        grammar: &str,
        go: &mut dyn FnMut() -> bool,
    ) -> Result<String, String> {
        let vocab = self.of.model.vocab();
        if self.instructions != instructions {
            self.start = None;
            self.ctx.clear_kv_cache();
            let head = vocab.tokenize(
                format!("<|im_start|>system\n{instructions}<|im_end|>\n").as_bytes(),
                false,
                true,
            );
            if head.len() + ANSWER >= CONTEXT as usize {
                return Err(
                    "this game has too many names for the assistant to read at once".into(),
                );
            }
            self.read(&head, 0, go)?;
            let state = self
                .ctx
                .state_seq_get(0, LlamaStateSeqFlags::empty())
                .map_err(words)?;
            self.start = Some((state, head.len()));
            self.instructions = instructions.into();
        }
        let (state, mut at) = self.start.take().ok_or("the assistant lost its place")?;
        self.ctx.clear_kv_cache();
        let restored = self.ctx.state_seq_set(&state, 0).map_err(words);
        self.start = Some((state, at));
        restored?;
        // The question is the creator's text: special tokens in it stay text.
        let mut ask = vocab.tokenize(b"<|im_start|>user\n", false, true);
        ask.extend(vocab.tokenize(question.as_bytes(), false, false));
        ask.extend(vocab.tokenize(
            b"<|im_end|>\n<|im_start|>assistant\n<think>\n\n</think>\n\n",
            false,
            true,
        ));
        if at + ask.len() + ANSWER > CONTEXT as usize {
            return Err("this text is too long for the assistant".into());
        }
        self.read(&ask, at, go)?;
        at += ask.len();

        let mut pick = LlamaSampler::chain_simple([
            LlamaSampler::grammar(&self.of.model, grammar, "root").map_err(words)?,
            LlamaSampler::greedy(),
        ]);
        let mut out = Vec::new();
        for _ in 0..ANSWER {
            if !go() {
                return Err("cancelled".into());
            }
            let t = pick.sample(&self.ctx, -1);
            if vocab.is_eog(t) {
                return String::from_utf8(out).map_err(words);
            }
            out.extend(vocab.token_to_piece(t, false, None));
            self.read(&[t], at, &mut || true)?;
            at += 1;
        }
        Err("the answer got too long".into())
    }
}
