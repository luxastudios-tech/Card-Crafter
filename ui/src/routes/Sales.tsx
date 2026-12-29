// Selling things in the game for real money: the creator's own store on their
// Cloudflare account, where players pay, and the codes. The purchases addon
// does the talking. See docs/purchases.md.
import { useCallback, useEffect, useState, type ReactNode } from "react";
import { Link, Navigate } from "react-router-dom";
import { errorMessage } from "../api/client";
import { pickFile, pickSaveFile } from "../sales/files";
import { ConfirmDialog, formatDate, Modal, Notice, PageHeader, Section } from "../components/ui";
import { itemName } from "../live/model";
import { useCardNames } from "../sales/useCardNames";
import { itemPrice } from "../sales/paid";
import { salesApi } from "../sales/salesApi";
import type { Product, Sale, SalesView } from "../sales/types";
import { NumberInput } from "../setup/controls";
import { useApp } from "../state/AppContext";
import { Consent } from "../terms/Consent";
import "../styles/sales.css";

type Say = (kind: "success" | "error" | "warning", text: string) => void;
const STAGES: Record<string, string> = {
  account: "Looking at your account…",
  database: "Making the list of sales…",
  service: "Putting your store online…",
  address: "Getting its address…",
  check: "Waiting for the address to work. This can take a minute…",
};

export function Sales() {
  const { project } = useApp();
  const [view, setView] = useState<SalesView | null>(null);
  const [status, setStatus] = useState<{ kind: "success" | "error" | "warning"; text: string } | null>(null);
  const say: Say = (kind, text) => setStatus({ kind, text });
  const { rules, cardName } = useCardNames(project?.summary.id);
  useEffect(() => {
    setView(null);
    if (project) void salesApi.view().then(setView, (e) => setStatus({ kind: "error", text: errorMessage(e) }));
  }, [project]);

  if (!project) return <Navigate to="/projects" replace />;
  const page = (inside: ReactNode) => (
    <>
      <PageHeader title="Sales" subtitle="Sell things in your game for real money. Players pay you directly, and codes unlock what they bought." />
      {status && (
        <Notice kind={status.kind} onDismiss={() => setStatus(null)}>
          {status.text}
        </Notice>
      )}
      {inside}
    </>
  );
  if (!view || !rules) return page(!status && <p className="muted">Loading…</p>);
  if (!view.addon)
    return page(
      <Section title="Get the purchases addon">
        <p>Selling is an addon, so games that sell nothing stay free of it. Install it and switch it on in Settings, under Plugins, then come back here.</p>
        <Link className="button primary" to="/settings">
          Open Settings
        </Link>
      </Section>,
    );
  if (!view.terms.agreement)
    return page(
      <Consent
        inside
        heading="Before you sell"
        view={view.terms}
        declineLabel="Not now"
        onDecline={() => window.history.back()}
        onAgree={async (hash) => {
          await salesApi.agree(hash);
          setView(await salesApi.view());
        }}
      >
        You are the seller, not LUXA Studios. Please read what that means, and confirm it once.
      </Consent>,
    );
  const off = !!project.readOnly;
  const ready = !!view.store.address && !!view.store.key;
  const named = (p: Product) => itemName(rules, p.item, cardName);
  return page(
    <>
      <Store view={view} ready={ready} off={off} onView={setView} say={say} />
      <Page key={view.store.page ?? ""} view={view} off={off} onView={setView} say={say} />
      <Section title="For sale">
        {view.products.length ? (
          <Products products={view.products} name={named} price={(p) => itemPrice(rules, p.item)} can={ready && view.keys} say={say} />
        ) : (
          <p>
            Nothing has a price in real money yet. Open the <Link to="/shop">Shop</Link>, choose something in it, and tick &quot;Sell for real money&quot;. Anything can be sold: cards, decks, looks, currency, card packs and Unlock Packs.
          </p>
        )}
      </Section>
      {ready && view.keys && <SalesList name={(id) => { const p = view.products.find((x) => x.id === id); return p ? named(p) : "No longer for sale"; }} say={say} />}
    </>,
  );
}

interface Part {
  view: SalesView;
  off: boolean;
  onView: (v: SalesView) => void;
  say: Say;
}

function Store({ view, ready, off, onView, say }: Part & { ready: boolean }) {
  const [busy, setBusy] = useState(false);
  const [renew, setRenew] = useState(false);
  const run = async (f: () => Promise<void>) => {
    setBusy(true);
    try {
      await f();
    } catch (e) {
      say("error", errorMessage(e));
    } finally {
      setBusy(false);
    }
  };
  const restore = () =>
    run(async () => {
      const path = await pickFile("Store backup", ["json"]);
      if (!path) return;
      onView(await salesApi.restore(path));
      say("success", "The store's keys are on this computer now.");
    });
  const backUp = () =>
    run(async () => {
      const path = await pickSaveFile("store-backup.json", "Store backup", ["json"]);
      if (!path) return;
      await salesApi.backUp(path);
      say("success", "Backup saved. Keep it somewhere safe, and to yourself: whoever has it can make codes for your game.");
    });
  if (!ready || renew)
    return (
      <Section title={renew ? "Set the store up again" : "Set up your store"}>
        <SetUpForm
          off={off || busy}
          again={renew}
          onDone={(v, answers) => {
            onView(v);
            setRenew(false);
            say(answers ? "success" : "warning", answers ? "Your store is online. Save a backup of it now." : "Your store is made, but its new address does not answer yet. Wait a few minutes, then choose Test the store.");
          }}
        />
        <div className="row wrap">
          {renew ? (
            <button type="button" onClick={() => setRenew(false)}>
              Cancel
            </button>
          ) : (
            <button type="button" disabled={off || busy} onClick={() => void restore()}>
              I have a backup of this store…
            </button>
          )}
        </div>
      </Section>
    );
  return (
    <Section title="Your store">
      <p>
        It runs on your own Cloudflare account at <code>{view.store.address}</code>. It knows your codes and which computers used them, and nothing about your players or their money.
      </p>
      {!view.keys && <Notice kind="warning">This computer does not have the store&apos;s keys, so it can&apos;t make codes. Restore the backup you saved.</Notice>}
      <div className="row wrap">
        {view.keys && (
          <>
            <button
              type="button"
              disabled={busy}
              onClick={() =>
                void run(async () => {
                  const current = await salesApi.check();
                  say(current ? "success" : "warning", current ? "Your store works, and signs with the key your game trusts." : "Your store works, but this addon has a newer version of it. Choose Set up again.");
                })
              }
            >
              Test the store
            </button>
            <button type="button" disabled={busy} onClick={() => void backUp()}>
              Save a backup…
            </button>
            <button type="button" disabled={off || busy} onClick={() => setRenew(true)}>
              Set up again
            </button>
          </>
        )}
        <button type="button" disabled={off || busy} onClick={() => void restore()}>
          Restore a backup…
        </button>
      </div>
    </Section>
  );
}

function SetUpForm({ off, again, onDone }: { off: boolean; again: boolean; onDone: (v: SalesView, answers: boolean) => void }) {
  const [token, setToken] = useState("");
  const [accounts, setAccounts] = useState<{ id: string; name: string }[] | null>(null);
  const [account, setAccount] = useState<string | null>(null);
  const [stage, setStage] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const go = async () => {
    setError(null);
    setStage("account");
    try {
      const r = await salesApi.setUp(token, account, setStage);
      if (r.accounts) {
        setAccounts(r.accounts);
        setAccount(r.accounts[0]?.id ?? null);
      } else onDone(r.view, r.answers);
    } catch (e) {
      setError(errorMessage(e));
    } finally {
      setStage(null);
    }
  };
  return (
    <form
      className="stack"
      onSubmit={(e) => {
        e.preventDefault();
        if (token.trim() && !stage) void go();
      }}
    >
      <p>
        {again
          ? "This renews the store on your account. Your codes and sales stay as they are."
          : "Your store is a small service that checks codes. It runs on your own Cloudflare account, and Homebrew sets it up for you. Cloudflare has a free plan; look at its limits before you sell a lot."}
      </p>
      <ol className="sales-steps">
        <li>
          Make a free account at <code>https://dash.cloudflare.com</code>, or sign in.
        </li>
        <li>
          Make a key that lets Homebrew put the store there. The page opens with everything filled in: choose <strong>Continue to summary</strong>, then <strong>Create Token</strong>, and copy it.
          <div>
            <button type="button" onClick={() => salesApi.openTokenPage().catch((e) => setError(errorMessage(e)))}>
              Open the token page
            </button>
          </div>
        </li>
        <li>
          <label>
            Paste the token here
            <input type="password" autoComplete="off" value={token} disabled={off || !!stage} onChange={(e) => setToken(e.target.value)} />
          </label>
          <span className="small muted">It is used once and not saved. You can delete it at Cloudflare afterwards.</span>
        </li>
      </ol>
      {accounts && (
        <label>
          Which Cloudflare account?
          <select value={account ?? ""} onChange={(e) => setAccount(e.target.value)}>
            {accounts.map((a) => (
              <option key={a.id} value={a.id}>
                {a.name}
              </option>
            ))}
          </select>
        </label>
      )}
      {error && <Notice kind="error">{error}</Notice>}
      <div className="row wrap">
        <button type="submit" className="primary" disabled={off || !!stage || !token.trim()}>
          Set up my store
        </button>
        {stage && <span role="status">{STAGES[stage] ?? "Working…"}</span>}
      </div>
    </form>
  );
}

function Page({ view, off, onView, say }: Part) {
  const [page, setPage] = useState(view.store.page ?? "");
  const save = () =>
    salesApi.savePage(page).then(
      (v) => {
        onView(v);
        say("success", "Saved. Players get it with the next version you publish.");
      },
      (e) => say("error", errorMessage(e)),
    );
  return (
    <Section title="Where players pay">
      <p>Sell the codes on any site you like, such as your own shop or a page where people can pay you. After each payment, the buyer needs one of your codes: let the shop send it by itself if it can hand out keys from a list, or send it yourself.</p>
      <div className="row wrap">
        <label className="sales-page">
          Address of that page
          <input value={page} maxLength={500} placeholder="https://" disabled={off} onChange={(e) => setPage(e.target.value)} />
        </label>
        <button type="button" disabled={off || page.trim() === (view.store.page ?? "")} onClick={() => void save()}>
          Save
        </button>
      </div>
    </Section>
  );
}

function Products({ products, name, price, can, say }: { products: Product[]; name: (p: Product) => string; price: (p: Product) => string; can: boolean; say: Say }) {
  const [making, setMaking] = useState<Product | null>(null);
  return (
    <>
      {products.some((p) => p.chance) && (
        <Notice kind="info">Some of this depends on chance, or is currency that can buy such things. You may sell it, but some countries and payment services limit or forbid that. Which rules apply to you is yours to check.</Notice>
      )}
      <ul className="plain-list sales-products" aria-label="Sold for real money">
        {products.map((p) => (
          <li key={p.id}>
            <span>
              <strong>{name(p)}</strong> <span className="muted">{p.shop}</span>
            </span>
            <span>{price(p)}</span>
            <button type="button" disabled={!can} onClick={() => setMaking(p)} aria-label={`Make codes for ${name(p)}`}>
              Make codes…
            </button>
          </li>
        ))}
      </ul>
      {!can && <p className="small muted">Set up your store first, then make codes here.</p>}
      {making && <MakeCodes product={making} name={name(making)} onClose={() => setMaking(null)} say={say} />}
    </>
  );
}

const whole = (v: number | null, most: number) => Math.max(1, Math.min(most, Math.round(v ?? 1)));

function MakeCodes({ product: p, name, onClose, say }: { product: Product; name: string; onClose: () => void; say: Say }) {
  const [count, setCount] = useState(10);
  const [computers, setComputers] = useState(p.spends ? 1 : 3);
  const [note, setNote] = useState("");
  const [codes, setCodes] = useState<string[] | null>(null);
  const [kept, setKept] = useState(false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const make = async () => {
    setBusy(true);
    setError(null);
    try {
      setCodes(await salesApi.makeCodes({ item: p.id, count, computers, note }));
      window.dispatchEvent(new Event(CHANGED));
    } catch (e) {
      setError(errorMessage(e));
    } finally {
      setBusy(false);
    }
  };
  const save = async () => {
    const path = await pickSaveFile("codes.txt", "Codes", ["txt"]);
    if (!path) return;
    try {
      await salesApi.writeCodes(path, codes!);
      setKept(true);
      say("success", `${codes!.length} codes saved.`);
    } catch (e) {
      setError(errorMessage(e));
    }
  };
  if (codes)
    return (
      <Modal title={`${codes.length} ${codes.length === 1 ? "code" : "codes"} for ${name}`} onClose={() => kept && onClose()}>
        <p>
          <strong>Copy or save them now.</strong> Your store keeps only fingerprints, so the codes can&apos;t be shown again.
        </p>
        {error && <Notice kind="error">{error}</Notice>}
        <textarea className="sales-codes" aria-label="The new codes" readOnly rows={Math.min(10, codes.length + 1)} value={codes.join("\n")} onFocus={(e) => e.target.select()} onCopy={() => setKept(true)} />
        <div className="modal-actions">
          <button type="button" className={kept ? undefined : "primary"} onClick={() => void save()}>
            Save as a file…
          </button>
          <button type="button" className={kept ? "primary" : undefined} onClick={onClose}>
            {kept ? "Done" : "Close, I have them"}
          </button>
        </div>
      </Modal>
    );
  return (
    <Modal title={`Codes for ${name}`} onClose={onClose}>
      <div className="stack">
        {error && <Notice kind="error">{error}</Notice>}
        <div className="row wrap">
          <NumberInput label="How many codes" value={count} min={1} max={1000} disabled={busy} onChange={(v) => setCount(whole(v, 1000))} />
          <NumberInput label="Computers each works on" value={computers} min={1} max={100} disabled={busy} onChange={(v) => setComputers(whole(v, 100))} />
        </div>
        {p.spends && <p className="small muted">Every computer gets everything, so with more than one computer a buyer could pass currency, packs or cards on to friends.</p>}
        <label>
          Note, only for you
          <input value={note} maxLength={200} placeholder="Winter sale" disabled={busy} onChange={(e) => setNote(e.target.value)} />
        </label>
        <div className="modal-actions">
          <button type="button" onClick={onClose}>
            Cancel
          </button>
          <button type="button" className="primary" disabled={busy} onClick={() => void make()}>
            {busy ? "Making…" : "Make codes"}
          </button>
        </div>
      </div>
    </Modal>
  );
}

/** New codes were made, so the list is old. */
const CHANGED = "homebrew-sales-changed";

function SalesList({ name, say }: { name: (item: string) => string; say: Say }) {
  const [find, setFind] = useState("");
  const [shown, setShown] = useState<{ sales: Sale[]; more: boolean } | null>(null);
  const [asking, setAsking] = useState<{ sale: Sale; change: "cancel" | "free" } | null>(null);
  const load = useCallback(async (find: string, after?: Sale[]) => {
    try {
      const r = await salesApi.sales(find, after?.length ?? 0);
      setShown({ sales: [...(after ?? []), ...r.sales], more: r.more });
    } catch (e) {
      say("error", errorMessage(e));
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);
  // Asked for by hand, so opening the page does not need the internet.
  useEffect(() => {
    const again = () => shown && void load(find);
    window.addEventListener(CHANGED, again);
    return () => window.removeEventListener(CHANGED, again);
  }, [shown, find, load]);
  const doIt = () => {
    const { sale, change } = asking!;
    setAsking(null);
    salesApi.change(sale.id, change).then(
      () => {
        say("success", change === "cancel" ? "Cancelled. The code no longer works, and games that used it take the goods back within a day of being opened online." : "The code can be used on new computers now.");
        void load(find);
      },
      (e) => say("error", errorMessage(e)),
    );
  };
  return (
    <Section title="Codes you made">
      <form
        className="row wrap"
        onSubmit={(e) => {
          e.preventDefault();
          void load(find);
        }}
      >
        <label>
          A code, its last four letters, or your note
          <input value={find} maxLength={60} onChange={(e) => setFind(e.target.value)} />
        </label>
        <button type="submit">{find.trim() ? "Find" : "Show the newest"}</button>
      </form>
      {shown && !shown.sales.length && <p className="muted">Nothing found.</p>}
      {!!shown?.sales.length && (
        <table className="sales-table">
          <thead>
            <tr>
              <th>Code</th>
              <th>For</th>
              <th>Note</th>
              <th>Made</th>
              <th>Computers</th>
              <th />
            </tr>
          </thead>
          <tbody>
            {shown.sales.map((s) => (
              <tr key={s.id} className={s.cancelled ? "muted" : undefined}>
                <td>
                  <code>…{s.hint}</code>
                </td>
                <td>{name(s.item)}</td>
                <td>{s.note}</td>
                <td>{formatDate(s.made)}</td>
                <td>{s.cancelled ? "Cancelled" : `${s.used} of ${s.computers}`}</td>
                <td className="sales-change">
                  {!s.cancelled && s.used > 0 && (
                    <button type="button" className="small" onClick={() => setAsking({ sale: s, change: "free" })}>
                      Allow a new computer
                    </button>
                  )}
                  {!s.cancelled && (
                    <button type="button" className="small danger" onClick={() => setAsking({ sale: s, change: "cancel" })}>
                      Cancel
                    </button>
                  )}
                </td>
              </tr>
            ))}
          </tbody>
        </table>
      )}
      {shown?.more && (
        <button type="button" onClick={() => void load(find, shown.sales)}>
          Show more
        </button>
      )}
      {asking && (
        <ConfirmDialog
          title={asking.change === "cancel" ? "Cancel this sale" : "Allow a new computer"}
          message={
            asking.change === "cancel"
              ? `The code ending in ${asking.sale.hint} stops working for good, and what it gave is taken back. Do this after you refunded the player; it does not send any money back itself.`
              : `The code ending in ${asking.sale.hint} can be used again, as if it were new. Computers that used it keep what they got.`
          }
          confirmLabel={asking.change === "cancel" ? "Cancel the sale" : "Allow"}
          danger={asking.change === "cancel"}
          onCancel={() => setAsking(null)}
          onConfirm={doIt}
        />
      )}
    </Section>
  );
}
