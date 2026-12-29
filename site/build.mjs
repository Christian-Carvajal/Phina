#!/usr/bin/env node
/**
 * Zero-dependency static site builder for Phina Chess Engine GitHub Pages.
 * Usage:
 *   node site/build.mjs          # Build from local repo metadata (Cargo.toml, networks/manifest.json, site/site-data.json)
 *   node site/build.mjs --live   # Also sync latest GitHub Release assets and live CCI ratings (safe fallback on error)
 */
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const repoRoot = path.resolve(__dirname, "..");
const distDir = path.join(__dirname, "dist");
const liveMode = process.argv.includes("--live");

function escapeHtml(str) {
  return String(str)
    .replace(/&/g, "&amp;")
    .replace(/</g, "&lt;")
    .replace(/>/g, "&gt;")
    .replace(/"/g, "&quot;");
}

function formatNum(n) {
  return Number(n).toLocaleString("en-US");
}

function readRepoMetadata() {
  const cargo = fs.readFileSync(path.join(repoRoot, "Cargo.toml"), "utf8");
  const verMatch = cargo.match(/^version\s*=\s*"([^"]+)"/m);
  const version = verMatch ? verMatch[1] : "1.1.0";

  const citation = fs.readFileSync(path.join(repoRoot, "CITATION.cff"), "utf8");
  const dateMatch = citation.match(/^date-released:\s*"?([0-9]{4}-[0-9]{2}-[0-9]{2})"?/m);
  const releaseDate = dateMatch ? dateMatch[1] : new Date().toISOString().slice(0, 10);

  const manifest = JSON.parse(fs.readFileSync(path.join(repoRoot, "networks", "manifest.json"), "utf8"));
  const activeNet = manifest.networks.find((n) => n.id === manifest.active_network) || manifest.networks[manifest.networks.length - 1];

  return { version, releaseDate, activeNet };
}

async function fetchJson(url, headers = {}) {
  const res = await fetch(url, {
    headers: { "User-Agent": "Phina-Pages-Builder/1.0", ...headers },
    signal: AbortSignal.timeout(12000)
  });
  if (!res.ok) throw new Error(`HTTP ${res.status} for ${url}`);
  return res.json();
}

function buildDownloadRows(items) {
  return items
    .map(
      (item) =>
        `            <div class="dl-item">\n` +
        `              <div><strong>${escapeHtml(item.title)}</strong><span>${escapeHtml(item.desc)}</span></div>\n` +
        `              <a class="dl-link" href="${escapeHtml(item.url)}">${escapeHtml(item.label)}</a>\n` +
        `            </div>`
    )
    .join("\n");
}

function buildAdditionalRatings(list) {
  if (!Array.isArray(list) || list.length === 0) return "";
  return list
    .map((entry) => {
      const rows = (entry.rows || [])
        .map((r) => `              <div class="score-row"><dt>${escapeHtml(r.label)}</dt><dd>${escapeHtml(r.value)}</dd></div>`)
        .join("\n");
      const links = (entry.links || [])
        .map((l) => `              <a href="${escapeHtml(l.url)}" target="_blank" rel="noopener noreferrer">${escapeHtml(l.label)}</a>`)
        .join("\n");
      return (
        `\n          <article class="rating-panel">\n` +
        `            <h3>${escapeHtml(entry.title)}</h3>\n` +
        `            <p>${escapeHtml(entry.summary)}</p>\n` +
        `            <dl class="score-list">\n${rows}\n            </dl>\n` +
        `            <div class="ext-links">\n${links}\n            </div>\n` +
        `          </article>`
      );
    })
    .join("\n");
}

async function main() {
  const siteData = JSON.parse(fs.readFileSync(path.join(__dirname, "site-data.json"), "utf8"));
  const repoMeta = readRepoMetadata();
  const repoUrl = `https://github.com/${siteData.repo}`;

  let version = repoMeta.version;
  let releaseDate = repoMeta.releaseDate;
  let tagName = `v${version}`;
  let releaseAssets = null;

  // Optional live sync for GitHub Releases + Computer Chess Index (CCI)
  const cci = { ...siteData.cci };

  if (liveMode) {
    try {
      const tokenHeaders = process.env.GITHUB_TOKEN ? { Authorization: `Bearer ${process.env.GITHUB_TOKEN}` } : {};
      const rel = await fetchJson(`https://api.github.com/repos/${siteData.repo}/releases/latest`, tokenHeaders);
      if (rel && rel.tag_name) {
        tagName = rel.tag_name;
        version = rel.tag_name.replace(/^v/i, "");
        if (rel.published_at) releaseDate = rel.published_at.slice(0, 10);
        if (Array.isArray(rel.assets)) releaseAssets = rel.assets;
        console.log(`[live] Synced GitHub Release ${tagName} (${releaseDate}, ${rel.assets?.length || 0} assets)`);
      }
    } catch (err) {
      console.warn(`[live] GitHub Release sync skipped (using local Cargo.toml): ${err.message}`);
    }

    try {
      const cciJson = await fetchJson(cci.jsonUrl);
      if (cciJson && Array.isArray(cciJson.Versions)) {
        const semvers = cciJson.Versions.filter((v) => /^\d+\.\d+\.\d+/.test(v.Version));
        if (semvers.length > 0) {
          cci.latestIndexedVersion = semvers[0].Version;
          cci.latestIndexedDate = semvers[0].Published || cci.latestIndexedDate;
        }
      }
      if (cciJson && Array.isArray(cciJson.DetailedEvaluationResults) && cciJson.DetailedEvaluationResults.length > 0) {
        const det = cciJson.DetailedEvaluationResults;
        const latestRated = det[0].Version;
        cci.ratedVersion = latestRated;
        const pick = (variant, tcPrefix) =>
          det.find((r) => r.Version === latestRated && r.Variant === variant && String(r.TimeControl).startsWith(tcPrefix));
        const fmt = (r, fallback) => (r ? `${formatNum(r.Elo)} Elo (+/- ${r.Range}, ${r.Matches}g)` : fallback);
        const e1v = pick("E1", "VLTC");
        const e1l = pick("E1", "LTC");
        const p1v = pick("P1", "VLTC");
        const p1l = pick("P1", "LTC");
        cci.e1Vltc = fmt(e1v, cci.e1Vltc);
        cci.e1Ltc = fmt(e1l, cci.e1Ltc);
        cci.p1Vltc = fmt(p1v, cci.p1Vltc);
        cci.p1Ltc = fmt(p1l, cci.p1Ltc);
        if (e1v && p1v) {
          cci.heroSummary = `${formatNum(e1v.Elo)} E1 / ${formatNum(p1v.Elo)} P1 VLTC (v${latestRated})`;
        } else if (e1v) {
          cci.heroSummary = `${formatNum(e1v.Elo)} E1 VLTC (v${latestRated})`;
        }
        console.log(`[live] Synced CCI ratings (rated v${cci.ratedVersion}, latest v${cci.latestIndexedVersion})`);
      }
    } catch (err) {
      console.warn(`[live] CCI sync skipped (using verified snapshot): ${err.message}`);
    }
  }

  const findAsset = (regex, fallbackUrl, fallbackLabel) => {
    if (releaseAssets) {
      const hit = releaseAssets.find((a) => regex.test(a.name));
      if (hit) return { url: hit.browser_download_url, label: hit.name };
    }
    return { url: fallbackUrl, label: fallbackLabel };
  };

  const baseLatest = `${repoUrl}/releases/latest/download`;
  const baseTag = `${repoUrl}/releases/download/${tagName}`;

  const winPgo = findAsset(/windows.*pgo\.exe$/i, `${baseTag}/phina-${version}-windows-x86-64-avx2-bmi2-pgo.exe`, `phina-${version}-windows-x86-64-avx2-bmi2-pgo.exe`);
  const winAvx512 = findAsset(/^phina-windows-x86-64-avx512-vnni\.exe$/i, `${baseLatest}/phina-windows-x86-64-avx512-vnni.exe`, "avx512-vnni.exe");
  const winAvx2Bmi2 = findAsset(/^phina-windows-x86-64-avx2-bmi2\.exe$/i, `${baseLatest}/phina-windows-x86-64-avx2-bmi2.exe`, "avx2-bmi2.exe");
  const winAvx2 = findAsset(/^phina-windows-x86-64-avx2\.exe$/i, `${baseLatest}/phina-windows-x86-64-avx2.exe`, "avx2.exe");
  const winPopcnt = findAsset(/^phina-windows-x86-64-popcnt\.exe$/i, `${baseLatest}/phina-windows-x86-64-popcnt.exe`, "popcnt.exe");

  const linAvx512 = findAsset(/^phina-linux-x86-64-avx512-vnni$/i, `${baseLatest}/phina-linux-x86-64-avx512-vnni`, "linux-avx512-vnni");
  const linAvx2Bmi2 = findAsset(/^phina-linux-x86-64-avx2-bmi2$/i, `${baseLatest}/phina-linux-x86-64-avx2-bmi2`, "linux-avx2-bmi2");
  const linAvx2 = findAsset(/^phina-linux-x86-64-avx2$/i, `${baseLatest}/phina-linux-x86-64-avx2`, "linux-avx2");
  const linPopcnt = findAsset(/^phina-linux-x86-64-popcnt$/i, `${baseLatest}/phina-linux-x86-64-popcnt`, "linux-popcnt");
  const linNeon = findAsset(/^phina-linux-aarch64-neon$/i, `${baseLatest}/phina-linux-aarch64-neon`, "linux-aarch64-neon");

  const macNeon = findAsset(/^phina-macos-aarch64-neon$/i, `${baseLatest}/phina-macos-aarch64-neon`, "macos-aarch64-neon");
  const macAvx2 = findAsset(/^phina-macos-x86-64-avx2$/i, `${baseLatest}/phina-macos-x86-64-avx2`, "macos-x86-64-avx2");
  const macPopcnt = findAsset(/^phina-macos-x86-64-popcnt$/i, `${baseLatest}/phina-macos-x86-64-popcnt`, "macos-x86-64-popcnt");

  const netAsset = findAsset(/\.nnue$/i, `${baseTag}/${repoMeta.activeNet.release_asset}`, repoMeta.activeNet.release_asset);
  const shaAsset = findAsset(/^SHA256SUMS\.txt$/i, `${baseLatest}/SHA256SUMS.txt`, "SHA256SUMS.txt");

  const downloadsWin = buildDownloadRows([
    { title: "Windows x86-64 AVX2+BMI2 (LLVM PGO)", desc: "Best pick for modern Intel and AMD Zen 3+ CPUs.", url: winPgo.url, label: "avx2-bmi2-pgo.exe" },
    { title: "Windows x86-64 AVX-512+VNNI", desc: "Fastest build on Intel 11th+ Gen and AMD Zen 4+.", url: winAvx512.url, label: "avx512-vnni.exe" },
    { title: "Windows x86-64 AVX2+BMI2", desc: "Standard CI build for modern x86-64-v3 Windows CPUs.", url: winAvx2Bmi2.url, label: "avx2-bmi2.exe" },
    { title: "Windows x86-64 AVX2", desc: "For AMD Zen 1/2 CPUs without fast BMI2.", url: winAvx2.url, label: "avx2.exe" },
    { title: "Windows x86-64 POPCNT", desc: "Fallback build for older 64-bit processors.", url: winPopcnt.url, label: "popcnt.exe" }
  ]);

  const downloadsLinux = buildDownloadRows([
    { title: "Linux x86-64 AVX-512+VNNI", desc: "High-throughput x86-64-v4 server and desktop binary.", url: linAvx512.url, label: "linux-avx512-vnni" },
    { title: "Linux x86-64 AVX2+BMI2", desc: "Portable x86-64-v3 Linux build.", url: linAvx2Bmi2.url, label: "linux-avx2-bmi2" },
    { title: "Linux x86-64 AVX2", desc: "For AMD Zen 1/2 Linux machines.", url: linAvx2.url, label: "linux-avx2" },
    { title: "Linux x86-64 POPCNT", desc: "Compatibility build for older 64-bit Linux systems.", url: linPopcnt.url, label: "linux-popcnt" },
    { title: "Linux ARM64 NEON", desc: "Raspberry Pi 4/5, Graviton, and Ampere ARM64 servers.", url: linNeon.url, label: "linux-aarch64-neon" }
  ]);

  const downloadsMacos = buildDownloadRows([
    { title: "macOS Apple Silicon (ARM64 NEON)", desc: "Native binary for Apple M1, M2, M3, and M4 Macs.", url: macNeon.url, label: "macos-aarch64-neon" },
    { title: "macOS Intel x86-64 AVX2", desc: "For Intel-based Macs with AVX2 support.", url: macAvx2.url, label: "macos-x86-64-avx2" },
    { title: "macOS Intel x86-64 POPCNT", desc: "Fallback build for older Intel Macs.", url: macPopcnt.url, label: "macos-x86-64-popcnt" }
  ]);

  const downloadsNet = buildDownloadRows([
    {
      title: `Standalone Default Network (${repoMeta.activeNet.id})`,
      desc: `${formatNum(repoMeta.activeNet.disk_bytes)} bytes for source builds or runtime EvalFile loading.`,
      url: netAsset.url,
      label: netAsset.label
    },
    {
      title: "Release SHA-256 Checksums",
      desc: "Verify every downloaded binary against release hashes.",
      url: shaAsset.url,
      label: "SHA256SUMS.txt"
    }
  ]);

  const cal = siteData.localCalibration;
  const jsonLdObj = {
    "@context": "https://schema.org",
    "@graph": [
      {
        "@type": "SoftwareApplication",
        "@id": `${siteData.siteUrl}#software`,
        name: siteData.engineName,
        alternateName: siteData.alternateNames,
        softwareVersion: version,
        datePublished: releaseDate,
        applicationCategory: "GameApplication",
        operatingSystem: "Windows, Linux, macOS",
        license: siteData.licenseUrl,
        downloadUrl: `${repoUrl}/releases/latest`,
        url: siteData.siteUrl,
        sameAs: [repoUrl, cci.profileUrl],
        description: `Phina Chess Engine is a free, open-source Rust UCI chess engine created and maintained by ${siteData.author} for playing and analyzing Standard Chess, Chess960 (FRC), and Double Fischer Random Chess (DFRC).`,
        author: { "@id": `${siteData.siteUrl}#author` },
        offers: { "@type": "Offer", price: "0", priceCurrency: "USD" }
      },
      {
        "@type": "SoftwareSourceCode",
        "@id": `${siteData.siteUrl}#source`,
        name: siteData.shortName,
        codeRepository: repoUrl,
        programmingLanguage: "Rust",
        license: siteData.licenseUrl,
        author: { "@id": `${siteData.siteUrl}#author` }
      },
      {
        "@type": "Person",
        "@id": `${siteData.siteUrl}#author`,
        name: siteData.author,
        url: siteData.authorUrl,
        sameAs: [siteData.authorUrl, repoUrl]
      },
      {
        "@type": "FAQPage",
        "@id": `${siteData.siteUrl}#faq`,
        mainEntity: [
          {
            "@type": "Question",
            name: "What is Phina Chess Engine?",
            acceptedAnswer: {
              "@type": "Answer",
              text: `Phina is a free, open-source Rust UCI chess engine created and maintained by ${siteData.author}. It runs on Windows, Linux, and macOS and plays Standard Chess, Chess960 (FRC), and Double Fischer Random Chess (DFRC).`
            }
          },
          {
            "@type": "Question",
            name: "Which Phina build should I download?",
            acceptedAnswer: {
              "@type": "Answer",
              text: "On Windows with modern Intel or AMD Zen 3+ processors, download the AVX2+BMI2 PGO binary. Pick avx512-vnni on Intel 11th+ Gen or AMD Zen 4+, avx2 on Zen 1/2, popcnt on older 64-bit CPUs, and aarch64-neon on Apple Silicon or ARM64 Linux."
            }
          },
          {
            "@type": "Question",
            name: "How do I install Phina in a chess GUI?",
            acceptedAnswer: {
              "@type": "Answer",
              text: `Open CuteChess, BanksiaGUI, En Croissant, Arena, or Nibbler, add a UCI engine, and pick the Phina executable you downloaded. Every binary embeds ${repoMeta.activeNet.id} at compile time, so no separate .nnue file is needed.`
            }
          },
          {
            "@type": "Question",
            name: "How strong is Phina, and who tests it?",
            acceptedAnswer: {
              "@type": "Answer",
              text: `Computer Chess Index (CCI) tracks Phina independently, publishing v${cci.ratedVersion} VLTC ratings of ${cci.e1Vltc} on E1 and ${cci.p1Vltc} on P1 while indexing v${cci.latestIndexedVersion} as the latest release. Across a ${cal.games}-game local CCRL Blitz 2+1 gauntlet, Phina ${cal.version} calibrates at ${cal.elo} with zero crashes or forfeits.`
            }
          },
          {
            "@type": "Question",
            name: "How do I play Chess960 or DFRC with Phina?",
            acceptedAnswer: {
              "@type": "Answer",
              text: "Turn on UCI_Chess960 in your chess GUI and load a Chess960 or Double Fischer Random starting position. Phina parses X-FEN and Shredder-FEN castling directly and evaluates asymmetric starting ranks natively."
            }
          },
          {
            "@type": "Question",
            name: "Who created Phina Chess Engine?",
            acceptedAnswer: {
              "@type": "Answer",
              text: `${siteData.author} created and maintains Phina Chess Engine and its default NNUE network ${repoMeta.activeNet.id} under the ${siteData.license} license.`
            }
          }
        ]
      }
    ]
  };

  const tokens = {
    SITE_URL: siteData.siteUrl,
    REPO_URL: repoUrl,
    LATEST_RELEASE_URL: `${repoUrl}/releases/latest`,
    ENGINE_NAME: siteData.engineName,
    SHORT_NAME: siteData.shortName,
    AUTHOR: siteData.author,
    LICENSE: siteData.license,
    LICENSE_LABEL: siteData.licenseLabel,
    VERSION: version,
    NET_ID: repoMeta.activeNet.id,
    NET_ARCH: escapeHtml(repoMeta.activeNet.architecture),
    CAL_VERSION: cal.version,
    CAL_ELO: cal.elo,
    CAL_ELO_SHORT: cal.eloShort,
    CAL_SCORE: cal.score,
    CAL_GAMES: cal.games,
    CAL_OPPONENTS: cal.opponents,
    CAL_TC: cal.timeControl,
    CAL_PARITY: cal.parityChecks,
    CAL_BENCH_1T: cal.bench1T,
    CAL_BENCH_4T: cal.bench4T,
    CCI_LIST_URL: cci.listUrl,
    CCI_PROFILE_URL: cci.profileUrl,
    CCI_RATED_VERSION: cci.ratedVersion,
    CCI_LATEST_VERSION: cci.latestIndexedVersion,
    CCI_LATEST_DATE: cci.latestIndexedDate,
    CCI_E1_VLTC: cci.e1Vltc,
    CCI_E1_LTC: cci.e1Ltc,
    CCI_P1_VLTC: cci.p1Vltc,
    CCI_P1_LTC: cci.p1Ltc,
    CCI_HERO_SUMMARY: cci.heroSummary,
    DOWNLOADS_WIN: downloadsWin,
    DOWNLOADS_LINUX: downloadsLinux,
    DOWNLOADS_MACOS: downloadsMacos,
    DOWNLOADS_NET: downloadsNet,
    ADDITIONAL_RATINGS_HTML: buildAdditionalRatings(siteData.additionalRatings),
    JSON_LD: JSON.stringify(jsonLdObj, null, 2)
      .split("\n")
      .map((line) => "  " + line)
      .join("\n")
  };

  let html = fs.readFileSync(path.join(__dirname, "template.html"), "utf8");
  for (const [k, v] of Object.entries(tokens)) {
    html = html.replaceAll(`{{${k}}}`, v);
  }
  const unresolved = html.match(/\{\{[A-Z0-9_]+\}\}/g);
  if (unresolved) {
    throw new Error(`Unresolved template tokens: ${unresolved.join(", ")}`);
  }

  fs.rmSync(distDir, { recursive: true, force: true });
  fs.mkdirSync(path.join(distDir, "assets"), { recursive: true });
  fs.writeFileSync(path.join(distDir, "index.html"), html, "utf8");

  // Copy brand assets
  fs.copyFileSync(path.join(repoRoot, "assets", "phina.png"), path.join(distDir, "assets", "phina.png"));
  fs.copyFileSync(path.join(repoRoot, "assets", "phina.svg"), path.join(distDir, "assets", "phina.svg"));
  const ogSrc = path.join(__dirname, "assets", "og-card.png");
  if (fs.existsSync(ogSrc)) {
    fs.copyFileSync(ogSrc, path.join(distDir, "assets", "og-card.png"));
  } else {
    fs.copyFileSync(path.join(repoRoot, "assets", "phina.png"), path.join(distDir, "assets", "og-card.png"));
  }

  // Copy static root verification files (e.g. Google Search Console, Bing Webmaster)
  const publicDir = path.join(__dirname, "public");
  if (fs.existsSync(publicDir)) {
    for (const entry of fs.readdirSync(publicDir, { withFileTypes: true })) {
      if (entry.isFile()) {
        fs.copyFileSync(path.join(publicDir, entry.name), path.join(distDir, entry.name));
      }
    }
  }

  // Generate sitemap.xml
  const lastMod = new Date().toISOString().slice(0, 10);
  const sitemap = `<?xml version="1.0" encoding="UTF-8"?>\n<urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9">\n  <url>\n    <loc>${siteData.siteUrl}</loc>\n    <lastmod>${lastMod}</lastmod>\n    <changefreq>weekly</changefreq>\n    <priority>1.0</priority>\n  </url>\n</urlset>\n`;
  fs.writeFileSync(path.join(distDir, "sitemap.xml"), sitemap, "utf8");

  // Generate robots.txt
  const robots = `User-agent: *\nAllow: /\n\nSitemap: ${siteData.siteUrl}sitemap.xml\n`;
  fs.writeFileSync(path.join(distDir, "robots.txt"), robots, "utf8");

  // Generate manifest.webmanifest
  const webmanifest = {
    name: siteData.engineName,
    short_name: siteData.shortName,
    start_url: ".",
    display: "standalone",
    background_color: "#130F0C",
    theme_color: "#130F0C",
    icons: [{ src: "assets/phina.png", sizes: "1024x1024", type: "image/png" }]
  };
  fs.writeFileSync(path.join(distDir, "manifest.webmanifest"), JSON.stringify(webmanifest, null, 2) + "\n", "utf8");

  // Generate llms.txt (concise factual reference for AI developer tools)
  const llmsTxt = `# ${siteData.engineName}

> Free, open-source, zero-dependency Rust UCI chess engine created and maintained by ${siteData.author} under ${siteData.license}.

## Key Facts
- Current Release: v${version} (${releaseDate})
- Creator: ${siteData.author} (${siteData.authorUrl})
- Website: ${siteData.siteUrl}
- Source Code: ${repoUrl}
- Latest Releases: ${repoUrl}/releases/latest
- License: ${siteData.license}
- Default NNUE Network: ${repoMeta.activeNet.id} (${repoMeta.activeNet.architecture}, ${formatNum(repoMeta.activeNet.disk_bytes)} bytes, SHA-256 ${repoMeta.activeNet.sha256})
- Supported Variants: Standard Chess, Chess960 (FRC), Double Fischer Random Chess (DFRC)
- Independent Ratings (Computer Chess Index): ${cci.profileUrl} (v${cci.ratedVersion}: E1 VLTC ${cci.e1Vltc}, E1 LTC ${cci.e1Ltc}, P1 VLTC ${cci.p1Vltc}, P1 LTC ${cci.p1Ltc}; latest indexed v${cci.latestIndexedVersion})
- Local v${cal.version} Calibration: ${cal.elo} on CCRL Blitz 2+1 scale over ${cal.games} games (${cal.score}, 0 errors)
- Verification: 0 cp max SIMD parity diff across ${cal.parityChecks} checks; deterministic 1T bench ${cal.bench1T}; 4T SMP bench ${cal.bench4T}

## Key Links
- [GitHub Repository](${repoUrl})
- [Download Latest Binaries](${repoUrl}/releases/latest)
- [Computer Chess Index Profile](${cci.profileUrl})
- [Elo Ledger](${repoUrl}/blob/main/docs/ELO_LEDGER.md)
- [NNUE Technical Specification](${repoUrl}/blob/main/docs/nnue-contract.md)
- [Citation Metadata](${repoUrl}/blob/main/CITATION.cff)
`;
  fs.writeFileSync(path.join(distDir, "llms.txt"), llmsTxt, "utf8");

  console.log(`Built Phina GitHub Pages site v${version} -> ${distDir}`);
}

main().catch((err) => {
  console.error(err);
  process.exit(1);
});
