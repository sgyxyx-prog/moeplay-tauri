import fs from "node:fs";
import path from "node:path";
import process from "node:process";
import { execFileSync } from "node:child_process";
import { fileURLToPath } from "node:url";

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const packageVersion = JSON.parse(fs.readFileSync(path.join(root, "package.json"), "utf8")).version;

export function canonicalUpdaterAssetName(version) {
  return `MoeGame_${version}_x64-setup.exe`;
}

export function createUpdaterManifest({
  version,
  artifactPath,
  signaturePath,
  repository,
  downloadBaseUrl,
  notes,
  publishedAt = new Date().toISOString(),
  assetName = path.basename(artifactPath),
}) {
  if (!fs.existsSync(artifactPath)) throw new Error(`Updater artifact is missing: ${artifactPath}`);
  if (!fs.existsSync(signaturePath)) throw new Error(`Updater signature is missing: ${signaturePath}`);
  const signature = fs.readFileSync(signaturePath, "utf8").trim();
  if (!signature) throw new Error(`Updater signature is empty: ${signaturePath}`);
  let url;
  if (downloadBaseUrl) {
    const parsed = new URL(downloadBaseUrl);
    if (parsed.protocol !== "https:") throw new Error(`downloadBaseUrl must use HTTPS: ${downloadBaseUrl}`);
    if (parsed.username || parsed.password || parsed.hash) throw new Error(`downloadBaseUrl must not contain credentials or hash: ${downloadBaseUrl}`);
    const base = downloadBaseUrl.replace(/\/+$/, "");
    url = `${base}/${encodeURIComponent(assetName)}`;
  } else {
    url = `https://github.com/${repository}/releases/download/v${version}/${encodeURIComponent(assetName)}`;
  }
  return {
    version,
    notes: notes?.trim() || `MoePlay v${version}`,
    pub_date: publishedAt,
    platforms: {
      "windows-x86_64": {
        signature,
        url,
      },
    },
  };
}

export function findUpdaterArtifact(directory, version) {
  const canonical = canonicalUpdaterAssetName(version);
  const candidates = fs.readdirSync(directory)
    .filter((name) => name.endsWith(".exe") && name.includes(version) && fs.existsSync(path.join(directory, `${name}.sig`)))
    .sort();
  // A previous local packaging pass may have left a canonical copy behind.
  // Prefer the fresh Tauri bundle so a rebuild cannot silently publish stale bytes.
  const bundles = candidates.filter(name => name !== canonical);
  if (bundles.length === 1) return path.join(directory, bundles[0]);
  if (candidates.length === 1 && candidates[0] === canonical) return path.join(directory, canonical);
  if (candidates.length !== 1) throw new Error(`Expected one signed NSIS updater artifact for ${version}, found ${candidates.length}`);
  return path.join(directory, candidates[0]);
}

export function prepareCanonicalUpdaterArtifact(directory, version) {
  const source = findUpdaterArtifact(directory, version);
  const target = path.join(directory, canonicalUpdaterAssetName(version));
  if (path.resolve(source) !== path.resolve(target)) {
    fs.copyFileSync(source, target);
    fs.copyFileSync(`${source}.sig`, `${target}.sig`);
  }
  return target;
}

function parseCliArgs(argv) {
  const parsed = { downloadBaseUrl: null, notes: null, output: null, version: null, nsisDir: null };
  for (let i = 0; i < argv.length; i += 1) {
    const arg = argv[i];
    if (arg === "--download-base-url") parsed.downloadBaseUrl = argv[++i];
    else if (arg === "--notes") parsed.notes = argv[++i];
    else if (arg === "--output") parsed.output = argv[++i];
    else if (arg === "--version") parsed.version = argv[++i];
    else if (arg === "--nsis-dir") parsed.nsisDir = argv[++i];
    else throw new Error(`Unknown option: ${arg}`);
  }
  return parsed;
}

export function run(argv = process.argv.slice(2)) {
  const cli = parseCliArgs(argv);
  const version = cli.version || process.env.MOEPLAY_RELEASE_VERSION || packageVersion;
  const downloadBaseUrl = cli.downloadBaseUrl || process.env.MOEPLAY_UPDATER_DOWNLOAD_BASE_URL || undefined;
  const notes = cli.notes || process.env.MOEPLAY_RELEASE_NOTES || undefined;
  let repository;
  if (!downloadBaseUrl) {
    const remote = process.env.GITHUB_REPOSITORY || execFileSync("git", ["remote", "get-url", "origin"], { cwd: root, encoding: "utf8" }).trim();
    repository = remote.replace(/^.*github\.com[:/]/, "").replace(/\.git$/, "");
    if (!/^[\w.-]+\/[\w.-]+$/.test(repository)) throw new Error("Set GITHUB_REPOSITORY to owner/repo");
  }
  const nsisDir = path.resolve(cli.nsisDir || process.env.MOEPLAY_NSIS_DIR || path.join(root, "src-tauri/target/release/bundle/nsis"));
  const output = path.resolve(cli.output || process.env.MOEPLAY_UPDATER_MANIFEST || path.join(root, "latest.json"));
  const artifactPath = prepareCanonicalUpdaterArtifact(nsisDir, version);
  const manifest = createUpdaterManifest({
    version,
    artifactPath,
    signaturePath: `${artifactPath}.sig`,
    repository,
    downloadBaseUrl,
    notes,
    assetName: canonicalUpdaterAssetName(version),
  });
  fs.writeFileSync(output, `${JSON.stringify(manifest, null, 2)}\n`);
  console.log(output);
}

if (process.argv[1] && path.resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  try { run(); } catch (error) { console.error(error.message); process.exitCode = 1; }
}
