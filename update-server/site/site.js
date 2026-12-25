const repo = "https://github.com/sgyxyx-prog/moeplay-tauri";
const el = id => document.getElementById(id);
const size = bytes => `${(bytes / 1024 / 1024).toFixed(1)} MB`;
const labels = {
  installer: "Windows · EXE 安装版（推荐）",
  msi: "Windows · MSI 安装版",
  portable: "Windows · Portable 便携 ZIP",
  release: "Android · 正式 Release",
  compat: "Android · 旧签名兼容包",
};
const shortLabels = {
  installer: "EXE 安装版",
  msi: "MSI 安装版",
  portable: "便携 ZIP",
  release: "Android APK",
  compat: "Android 兼容包",
};
const channelOrder = { installer: 1, msi: 2, portable: 3, release: 4, compat: 5 };
const assetUrl = (version, file) => `/downloads/${encodeURIComponent(version)}/${encodeURIComponent(file)}`;

async function previousAndroidRelease(currentVersion) {
  const response = await fetch("/versions.json", { cache: "no-store" });
  if (!response.ok) return null;
  const versions = await response.json();
  if (!Array.isArray(versions)) return null;
  const number = version => version.split(".").reduce((value, part) => value * 1000 + Number(part), 0);
  const candidates = versions
    .filter(version => /^\d+\.\d+\.\d+$/.test(version) && number(version) < number(currentVersion))
    .sort((left, right) => number(right) - number(left));
  for (const version of candidates) {
    const archive = await fetch(`/versions/${version}/release-manifest.json`, { cache: "no-store" });
    if (!archive.ok) continue;
    const manifest = await archive.json();
    const asset = manifest.assets?.find(
      item => item.platform === "android" && item.channel === "release" && typeof item.file === "string" && !/[\\/]/.test(item.file),
    );
    if (asset) return { version, asset };
  }
  return null;
}

function hasBoundAndroidCoverage(release, assets, channel) {
  const evidence = release.androidVerification?.[channel] ?? release.androidUpgradeReports?.[channel] ?? release.androidReports?.[channel];
  const report = evidence?.report ?? evidence;
  const asset = assets.find(item => item.channel === channel && item.platform === "android");
  const apkSha256 = report?.apkSha256 ?? report?.apkSHA256 ?? evidence?.apkSha256;
  const certificate = report?.certificateFingerprint ?? report?.certificateSha256 ?? report?.certFingerprint;
  const packageName = report?.packageName ?? report?.package;
  const device = report?.device ?? report?.deviceModel ?? evidence?.device;
  const checks = report?.dataCheck ?? report?.dataChecks;
  const checksPassed = checks && typeof checks === "object" && Object.keys(checks).length > 0
    && Object.values(checks).every(check => check === true || check?.passed === true);
  return release.androidCompatibilityVerified === true && asset && typeof packageName === "string"
    && Number.isInteger(report?.versionCode ?? report?.toVersionCode)
    && /^[a-f0-9]{64}$/i.test(apkSha256 ?? "") && asset.sha256.toLowerCase() === apkSha256.toLowerCase()
    && /^(?:[a-f0-9]{2}:){15}[a-f0-9]{2}$|^[a-f0-9]{64}$/i.test(certificate ?? "")
    && (typeof device === "string" || (device && typeof device === "object"))
    && (report?.coverageUpgrade === true || report?.coveragePassed === true)
    && (report?.dataPreserved === true || report?.dataCheck === true || checksPassed);
}

async function loadRelease() {
  try {
    const response = await fetch("release-manifest.json", { cache: "no-store" });
    if (!response.ok) throw new Error("版本清单暂时不可用");
    const release = await response.json();
    if (!/^\d+\.\d+\.\d+$/.test(release.version) || !Array.isArray(release.assets)) {
      throw new Error("版本清单格式错误");
    }
    const assets = release.assets
      .filter(a => typeof a.file === "string" && !/[\\/]/.test(a.file) && Number.isFinite(a.size) && /^[a-f0-9]{64}$/.test(a.sha256))
      .sort((a, b) => (channelOrder[a.channel] ?? 99) - (channelOrder[b.channel] ?? 99));

    el("version-label").textContent = `v${release.version}`;
    el("release-status").textContent = `v${release.version} · ${new Date(release.publishedAt).toLocaleDateString("zh-CN")} 发布 · 本站直链`;
    el("build-identity").textContent = `构建提交 ${release.commit} · 全部安装包由本站直接提供下载并附 SHA-256 校验`;

    // 立即绑定主下载按钮（直链 + download 属性，点击直接下载不跳转）
    for (const [id, channel] of [["windows-download", "installer"], ["android-download", "release"]]) {
      const asset = assets.find(a => a.channel === channel);
      if (!asset) continue;
      const btn = el(id);
      btn.href = assetUrl(release.version, asset.file);
      btn.setAttribute("download", asset.file);
      btn.querySelector("small").textContent = `v${release.version} · ${size(asset.size)} · ${asset.architecture.toUpperCase()} 直链`;
    }

    // 首屏直链安装包快捷条（EXE / MSI / 便携 ZIP 一步直达，无需滚动）
    const quick = el("quick-packages");
    if (quick) {
      quick.innerHTML = "";
      for (const asset of assets.filter(a => a.platform === "windows")) {
        const link = document.createElement("a");
        link.className = "quick-pkg";
        link.href = assetUrl(release.version, asset.file);
        link.setAttribute("download", asset.file);
        const name = document.createElement("strong");
        name.textContent = `↓ ${shortLabels[asset.channel] ?? asset.file}`;
        const meta = document.createElement("span");
        meta.textContent = size(asset.size);
        link.append(name, meta);
        quick.append(link);
      }
    }

    // 立即渲染更新说明和本站安装包清单（绝不被旧版 Android 历史查找阻塞）
    const notesEl = el("release-notes");
    notesEl.innerHTML = "";
    for (const note of release.notes ?? []) {
      const li = document.createElement("li");
      li.textContent = note;
      notesEl.append(li);
    }

    const listEl = el("asset-list");
    listEl.innerHTML = "";
    for (const asset of assets) {
      const row = document.createElement("article");
      row.className = "asset";
      const copy = document.createElement("div");
      const title = document.createElement("h3");
      title.textContent = labels[asset.channel] ?? asset.file;
      const info = document.createElement("p");
      info.textContent = `${asset.file} · ${size(asset.size)}`;
      const hash = document.createElement("p");
      const code = document.createElement("code");
      code.textContent = `SHA-256 ${asset.sha256}`;
      hash.append(code);
      copy.append(title, info, hash);

      const download = document.createElement("a");
      download.className = "direct-btn";
      download.href = assetUrl(release.version, asset.file);
      download.setAttribute("download", asset.file);
      download.textContent = "直接下载 ↓";
      download.setAttribute("aria-label", `直接下载 ${title.textContent}`);
      row.append(copy, download);
      listEl.append(row);
    }

    el("compatibility").textContent = hasBoundAndroidCoverage(release, assets, "release") && hasBoundAndroidCoverage(release, assets, "compat")
      ? "本版兼容包已完成旧证书核验和实机覆盖安装测试，可用于旧 Debug 渠道保留数据升级。仍建议先备份。"
      : "兼容包尚未完成实机覆盖验收，不承诺保留数据升级。请先备份，再选择与你当前安装一致的签名渠道。";

    // 若本版仅发 Windows，异步回填本站托管的上一版 Android APK（不阻塞首屏）
    if (!assets.some(asset => asset.platform === "android" && asset.channel === "release")) {
      const andBtn = el("android-download");
      if (!andBtn.hasAttribute("download")) {
        andBtn.querySelector("small").textContent = "正在读取本站 Android 直链…";
      }
      void previousAndroidRelease(release.version).then(previous => {
        if (!previous) {
          if (!andBtn.hasAttribute("download")) {
            andBtn.querySelector("small").textContent = "暂未提供 Android 直链";
          }
          return;
        }
        andBtn.href = assetUrl(previous.version, previous.asset.file);
        andBtn.setAttribute("download", previous.asset.file);
        andBtn.querySelector("small").textContent = `v${previous.version} · 本站直链（Android 上一版）`;
      }).catch(() => {});
    }
  } catch (error) {
    // 仅在清单完全读取失败时兜底到 GitHub
    const winBtn = el("windows-download");
    const andBtn = el("android-download");
    if (winBtn) {
      winBtn.href = `${repo}/releases`;
      winBtn.removeAttribute("download");
      winBtn.querySelector("small").textContent = "前往 GitHub 备用下载";
    }
    if (andBtn) {
      andBtn.href = `${repo}/releases`;
      andBtn.removeAttribute("download");
      andBtn.querySelector("small").textContent = "前往 GitHub 备用下载";
    }
    el("release-status").textContent = `${error.message}，请使用 GitHub 备用下载。`;
  }
}

async function loadVersions() {
  try {
    const response = await fetch("/versions.json", { cache: "no-store" });
    if (!response.ok) return;
    const versions = await response.json();
    const container = el("version-list");
    container.innerHTML = "";
    for (const version of [...versions].reverse()) {
      if (!/^\d+\.\d+\.\d+$/.test(version)) continue;
      const link = document.createElement("a");
      link.href = `/versions/${version}/`;
      link.textContent = `v${version}`;
      container.append(link);
    }
  } catch { /* ignore */ }
}

void loadRelease();
void loadVersions();
