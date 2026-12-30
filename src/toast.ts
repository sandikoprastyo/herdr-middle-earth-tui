// A Windows notification, drawn by toast.ps1.
import { execFile } from "node:child_process";
import fs from "node:fs";
import path from "node:path";

// Never rejects for a missing toast: the status line matters more.
export const toast = (title: string, body: string) => new Promise<void>((resolve) => {
  execFile("powershell", ["-NoProfile", "-NonInteractive", "-Command", fs.readFileSync(path.join(import.meta.dirname, "toast.ps1"), "utf8")],
    { windowsHide: true, timeout: 10_000, env: { ...process.env, HME_TITLE: title, HME_BODY: body } },
    (error, _stdout, stderr) => {
      if (error) console.error(stderr.trim() || error.message);
      resolve();
    });
});
