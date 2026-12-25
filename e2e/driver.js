import { spawn } from "node:child_process";
import os from "node:os";
import path from "node:path";

/** Start a tauri-driver; `stop` ends it with everything it started. */
export function startDriver(args, options) {
  const exe = process.env.TAURI_DRIVER ?? path.resolve(os.homedir(), ".cargo", "bin", process.platform === "win32" ? "tauri-driver.exe" : "tauri-driver");
  // WebKitWebDriver ends the app only after it has answered that the session
  // is over. Killed in between, it leaves the app running, which then keeps
  // its project locked for the next spec. In a group of their own they end together.
  const group = process.platform !== "win32";
  const driver = spawn(exe, args, { ...options, detached: group });
  const signal = (s) => {
    try {
      process.kill(-driver.pid, s);
      return true;
    } catch {
      return false; // nobody is left
    }
  };
  // Also when the tests are interrupted.
  if (group) process.once("exit", () => signal("SIGTERM"));
  const stop = async () => {
    if (!group) return void driver.kill();
    signal("SIGTERM");
    for (let i = 0; signal(0) && i < 100; i++) {
      if (i === 50) signal("SIGKILL");
      await new Promise((done) => setTimeout(done, 100));
    }
  };
  return { stop };
}
