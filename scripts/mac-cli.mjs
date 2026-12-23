import { execFileSync } from "node:child_process";
import { join } from "node:path";

const { TAURI_ENV_TARGET_TRIPLE: target, TAURI_ENV_DEBUG: debug } = process.env;

if (target === "universal-apple-darwin") {
  const cli = (triple) => join(import.meta.dirname, "..", "target", triple, debug === "true" ? "debug" : "release", "laminar-cli");
  const parts = ["aarch64-apple-darwin", "x86_64-apple-darwin"].map(cli);
  execFileSync("lipo", ["-create", "-output", cli(target), ...parts], { stdio: "inherit" });
}
