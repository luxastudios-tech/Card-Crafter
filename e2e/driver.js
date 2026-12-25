import { execFileSync, spawn } from "node:child_process";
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
  // The app and WebKit's own processes, which store what the page kept.
  const busy = () =>
    execFileSync("ps", ["-eo", "pgid=,stat=,comm="], { encoding: "utf8" })
      .split("\n")
      .map((l) => l.trim().split(/\s+/))
      .some(([pgid, stat, name]) => Number(pgid) === driver.pid && !stat.startsWith("Z") && !/^(tauri-driver|WebKitWebDriver)/.test(name));
  const stop = async () => {
    if (!group) return void driver.kill();
    // Usually they end by themselves, and the next spec finds all of it.
    for (let i = 0; busy() && i < 50; i++) await new Promise((done) => setTimeout(done, 100));
    signal("SIGTERM");
    for (let i = 0; signal(0) && i < 100; i++) {
      if (i === 50) signal("SIGKILL");
      await new Promise((done) => setTimeout(done, 100));
    }
  };
  return { stop };
}
