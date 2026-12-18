// Sign the archive and the executable that the portable launcher will reuse offline.
const { createHash, createPrivateKey, createPublicKey, sign } = require("node:crypto");
const { execFileSync } = require("node:child_process");
const { readFileSync, writeFileSync } = require("node:fs");
const { join } = require("node:path");

const windows = "Acrux-Alpha.exe";
const linux = "Acrux-linux-x86_64.tar.gz";
const mac = "Acrux-macos-universal.zip";
const digest = data => createHash("sha256").update(data).digest("hex");

function manifest(key, run, commit, asset, archive, binary) {
  if (!Number.isSafeInteger(run) || run <= 0 || !/^[a-f0-9]{40}$/.test(commit) ||
      ![windows, linux, mac].includes(asset) || !archive.length || !binary.length) {
    throw new Error("Invalid alpha build inputs");
  }
  const data = JSON.stringify({ format: "acrux-alpha-v1", run, commit, asset,
    size: archive.length, sha256: digest(archive), executable: digest(binary) });
  return data + "\n" + sign(null, Buffer.from(data), key).toString("hex") + "\n";
}

if (require.main === module) {
  const { GITHUB_SHA, GITHUB_RUN_NUMBER, GITHUB_REF, GITHUB_REPOSITORY } = process.env;
  if (GITHUB_REF !== "refs/heads/dev" || GITHUB_REPOSITORY !== "XxErone2xX/Acrux-app") {
    throw new Error("Only official dev builds can be signed");
  }
  const key = createPrivateKey(process.env.ACRUX_ALPHA_DESKTOP_SIGNING_KEY);
  delete process.env.ACRUX_ALPHA_DESKTOP_SIGNING_KEY;
  const publicKey = createPublicKey(key).export({ format: "jwk" });
  if (publicKey.crv !== "Ed25519" || Buffer.from(publicKey.x, "base64url").toString("hex")
      !== readFileSync(join(__dirname, "alpha-public.hex"), "utf8").trim()) {
    throw new Error("Wrong desktop signing key");
  }
  const targets = process.argv[2] === "windows" ? [windows] : [linux, mac];
  for (const asset of targets) {
    const archive = readFileSync(asset);
    const options = { maxBuffer: 256 * 1024 * 1024 };
    const binary = asset === windows ? archive : asset === linux
      ? execFileSync("/usr/bin/tar", ["-xOzf", asset, "Acrux/acrux"], options)
      : execFileSync("/usr/bin/unzip", ["-p", asset, "Acrux.app/Contents/MacOS/acrux"], options);
    writeFileSync(asset + ".update", manifest(key, Number(GITHUB_RUN_NUMBER), GITHUB_SHA, asset, archive, binary));
  }
}
module.exports = { manifest };
