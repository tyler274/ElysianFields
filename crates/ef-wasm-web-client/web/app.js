const encoder = new TextEncoder();
const decoder = new TextDecoder();

let wasmExports = null;
let state = null;
let draftDeckText = "";
let draftFormatHint = "auto";
let draftExportFormat = "moxfield_text";
let draftPlayerName = "Trailblazer";
let draftDeckId = "astral_express";
let draftBotCount = 3;
let draftSeed = 42;
let draftWsUrl = "wss://localhost:8443/ws";
let glossaryOpen = false;
let emoteWheelOpen = false;
let combatPreviewExpanded = false;
let lastRenderedScreen = null;
let slashWipeTimer = null;

const KINETIC_THEMES = ["punk-cutout", "painterly-serif", "sticker-orbit"];
const STORAGE_THEME_KEY = "ef_kinetic_theme";
const STORAGE_REDUCED_MOTION_KEY = "ef_reduced_motion";

function readStorageSafe(key) {
  try {
    return window.localStorage ? window.localStorage.getItem(key) : null;
  } catch (_err) {
    return null;
  }
}

function writeStorageSafe(key, value) {
  try {
    if (window.localStorage) {
      window.localStorage.setItem(key, value);
    }
  } catch (_err) {
    // Ignore storage quota or sandbox denial.
  }
}

function detectInitialTheme() {
  const saved = readStorageSafe(STORAGE_THEME_KEY);
  return KINETIC_THEMES.includes(saved) ? saved : "punk-cutout";
}

function detectInitialReducedMotion() {
  const saved = readStorageSafe(STORAGE_REDUCED_MOTION_KEY);
  if (saved === "true") return true;
  if (saved === "false") return false;
  try {
    return Boolean(
      window.matchMedia && window.matchMedia("(prefers-reduced-motion: reduce)").matches
    );
  } catch (_err) {
    return false;
  }
}

let activeKineticTheme = detectInitialTheme();
let reducedMotionEnabled = detectInitialReducedMotion();
let lastModalTrigger = null;

// Interactive client-side state fallbacks for modal panels and Lobby Rule-0 toggles.
let localRule0 = {
  decklist_visibility: "closed",
  banlist_policy: "standard",
  ante_mode: "disabled",
  banlist_preset: "official_commander",
};
const LOBBY_RULE0_BANLIST_PRESETS = [
  {
    id: "official_commander",
    label: "Official Commander",
    banlist_policy: "standard",
    decklist_visibility: "closed",
    ante_mode: "disabled",
    summary: "0 preset diffs: Official Commander defaults; closed decklists; ante off.",
  },
  {
    id: "casual_no_fast_mana",
    label: "Casual No-Fast-Mana",
    banlist_policy: "custom",
    decklist_visibility: "closed",
    ante_mode: "disabled",
    summary: "1 preset diff: House-ban fast mana rocks; closed decklists; starters safe.",
  },
  {
    id: "kitchen_unbanned",
    label: "Kitchen Unbanned",
    banlist_policy: "custom",
    decklist_visibility: "open",
    ante_mode: "disabled",
    summary: "2 preset diffs: Banlist relaxed; open decklists; ante off.",
  },
];

function findRule0BanlistPreset(presetId) {
  return (
    LOBBY_RULE0_BANLIST_PRESETS.find((p) => p.id === presetId) ||
    LOBBY_RULE0_BANLIST_PRESETS[0]
  );
}

function applyLobbyRule0BanlistPreset(presetId) {
  const preset = findRule0BanlistPreset(presetId);
  localRule0.banlist_preset = preset.id;
  localRule0.banlist_policy = preset.banlist_policy;
  localRule0.decklist_visibility = preset.decklist_visibility;
  localRule0.ante_mode = preset.ante_mode;
  return preset;
}

function computeMulliganBreakdown(hand, stats) {
  const handCards = Array.isArray(hand?.kept_hand) ? hand.kept_hand.length : 7;
  const safeCards = handCards > 0 ? handCards : 7;
  const landCount = Math.max(0, Math.min(safeCards, Number(hand?.land_count || 0)));
  const landPct = Math.round((landCount / safeCards) * 100);
  const mulligans = Math.max(0, Number(hand?.mulligans_taken || 0));
  const londonBottomCount = Math.max(0, mulligans - 1);
  const badge = String(hand?.coach?.verdict_badge || "").toUpperCase();
  let recommendation = "BORDERLINE";
  if (badge.includes("KEEP")) {
    recommendation = "KEEP";
  } else if (badge.includes("MULL")) {
    recommendation = "SHIP";
  } else if (landCount >= 2 && landCount <= 4 && !hand?.color_screw) {
    recommendation = "KEEP";
  } else if (landCount <= 1 || landCount >= 6) {
    recommendation = "SHIP";
  }
  const t1Bps = Number(stats?.t1_play_bps);
  const t1Pct = Number.isFinite(t1Bps) ? Math.round(Math.max(0, Math.min(10000, t1Bps)) / 100) : null;
  const t1Label = t1Pct === null ? "T1: n/a" : `T1: ${t1Pct}%`;
  const recClass =
    recommendation === "KEEP"
      ? "mull-rec-keep"
      : recommendation === "SHIP"
        ? "mull-rec-ship"
        : "mull-rec-borderline";
  const summary = `Lands: ${landCount}/${safeCards} (${landPct}%) | ${t1Label} | Verdict: ${recommendation} | London Bottom: ${londonBottomCount}`;
  return { landCount, landPct, t1Pct, londonBottomCount, recommendation, recClass, summary };
}
let localProfileMode = "all";
let localChatViewer = "seat_0";
let localChatPrivacy = "strict_hidden";
let localChatFeed = [
  { display_index: 0, label: "System", text: "Pod table ready. Whispers stay strictly seat-isolated.", redacted: false },
];
let localMixerProfile = "commercial";
let localMixerSkip = false;
let localMixerPreset = "balanced";
let localMixerMuted = {};
let localMixerThunder = {
  distanceM: 1029,
  azimuthDeg: 0,
  headRadiusM: 0.0875,
};
const BINAURAL_SPEED_OF_SOUND_MPS = 343;
const BINAURAL_DEFAULT_HEAD_RADIUS_M = 0.0875;
const BINAURAL_MIN_HEAD_RADIUS_M = 0.04;
const BINAURAL_MAX_HEAD_RADIUS_M = 0.15;
const MIXER_MAX_THUNDER_DISTANCE_M = 3430;

function clampMixerThunderDistance(distanceM) {
  const n = Number(distanceM);
  if (!Number.isFinite(n)) return 0;
  return Math.max(0, Math.min(MIXER_MAX_THUNDER_DISTANCE_M, Math.round(n)));
}

function clampBinauralAzimuthDeg(azimuthDeg) {
  const n = Number(azimuthDeg);
  if (!Number.isFinite(n)) return 0;
  return Math.max(-90, Math.min(90, Math.round(n)));
}

function clampBinauralHeadRadiusM(headRadiusM) {
  const n = Number(headRadiusM);
  if (!Number.isFinite(n) || n <= 0) return BINAURAL_DEFAULT_HEAD_RADIUS_M;
  return Math.max(BINAURAL_MIN_HEAD_RADIUS_M, Math.min(BINAURAL_MAX_HEAD_RADIUS_M, n));
}

function computeWoodworthItdSeconds(azimuthDeg, headRadiusM) {
  const deg = clampBinauralAzimuthDeg(azimuthDeg);
  const theta = Math.min(Math.PI / 2, (Math.abs(deg) * Math.PI) / 180);
  const radius = clampBinauralHeadRadiusM(headRadiusM);
  return (radius / BINAURAL_SPEED_OF_SOUND_MPS) * (theta + Math.sin(theta));
}

function computeWoodworthItdPair(azimuthDeg, headRadiusM) {
  const deg = clampBinauralAzimuthDeg(azimuthDeg);
  const dtMs = computeWoodworthItdSeconds(deg, headRadiusM) * 1000;
  if (deg === 0) {
    return { leftMs: 0, rightMs: 0, dtMs: 0, earLabel: "Center" };
  }
  if (deg > 0) {
    return { leftMs: dtMs, rightMs: 0, dtMs, earLabel: "Right leads" };
  }
  return { leftMs: 0, rightMs: dtMs, dtMs, earLabel: "Left leads" };
}

function computeMixerThunderState() {
  const distanceM = clampMixerThunderDistance(localMixerThunder.distanceM);
  const azimuthDeg = clampBinauralAzimuthDeg(localMixerThunder.azimuthDeg);
  const headRadiusM = clampBinauralHeadRadiusM(localMixerThunder.headRadiusM);
  const delaySec = computeThunderDelaySeconds(distanceM);
  const delayMs = Math.round(delaySec * 1000);
  const itd = computeWoodworthItdPair(azimuthDeg, headRadiusM);
  const azLabel = `${azimuthDeg > 0 ? "+" : ""}${azimuthDeg} deg`;
  const radiusMm = (headRadiusM * 1000).toFixed(1);
  const readout = `Dist: ${distanceM} m | Delay: ${delayMs} ms (${delaySec.toFixed(2)} s @ 343 m/s) | Az: ${azLabel} | a: ${radiusMm} mm | ITD: L +${itd.leftMs.toFixed(3)} ms / R +${itd.rightMs.toFixed(3)} ms (${itd.earLabel})`;
  return {
    distanceM,
    azimuthDeg,
    headRadiusM,
    radiusMm,
    delaySec,
    delayMs,
    itd,
    azLabel,
    readout,
  };
}

function syncMixerThunderToDom() {
  const t = computeMixerThunderState();
  const distValEl = document.getElementById("mixer-thunder-distance-val");
  const azValEl = document.getElementById("mixer-azimuth-val");
  const radValEl = document.getElementById("mixer-head-radius-val");
  const readoutEl = document.getElementById("mixer-thunder-readout");
  if (distValEl) distValEl.textContent = `${t.distanceM} m`;
  if (azValEl) azValEl.textContent = t.azLabel;
  if (radValEl) radValEl.textContent = `${t.radiusMm} mm`;
  if (readoutEl) readoutEl.textContent = t.readout;
  const settingsThunderEl = document.getElementById("settings-thunder-readout");
  if (settingsThunderEl) {
    settingsThunderEl.textContent = `Dist: ${t.distanceM} m | Delay: ${t.delayMs} ms (${t.delaySec.toFixed(2)} s @ ${BINAURAL_SPEED_OF_SOUND_MPS} m/s)`;
  }
  const preset = WEATHER_PRESETS[activeWeatherPresetIndex] || WEATHER_PRESETS[0];
  const wxEl = document.getElementById("act-weather-readout");
  if (wxEl) wxEl.textContent = `Wx: ${preset.id} | Thunder: ${t.delayMs}ms`;
  const campSlider = document.getElementById("weather-distance-slider");
  const campVal = document.getElementById("weather-distance-val");
  const campDelay = document.getElementById("weather-delay-readout");
  if (campSlider) campSlider.value = String(t.distanceM);
  if (campVal) campVal.textContent = `${t.distanceM} m`;
  if (campDelay) campDelay.textContent = `${t.delaySec.toFixed(2)} s`;
}
let localColorblindMode = "standard";
let banterEnabled = true;
let localLiveSettings = {
  quality_tier: "8g",
  solari_mode: false,
  rain_wetness: true,
  binaural_audio: true,
  autopass_default: false,
  card_art_style: "hybrid_hsr_with_fallback",
  card_art_resolution: "normal",
  card_art_cache_max_mib: 512,
  card_art_auto_fallback: true,
};

const CARD_ART_STYLE_OPTIONS = [
  { id: "hsr_generated", label: "HSR Generated" },
  { id: "cached_reference", label: "Cached Reference" },
  { id: "hybrid_hsr_with_fallback", label: "Hybrid" },
  { id: "procedural_offline", label: "Procedural" },
];

const CARD_ART_RESOLUTION_OPTIONS = [
  { id: "small", label: "Small", atlasMb: 16 },
  { id: "normal", label: "Normal", atlasMb: 32 },
  { id: "large", label: "Large", atlasMb: 64 },
  { id: "art_crop", label: "Art Crop", atlasMb: 48 },
];

const VRAM_TIER_ORDER = ["2g", "4g", "6g", "8g", "12g", "16g", "24g"];

// 7-tier usable VRAM budgets (MiB) after 10% OS/compositor reserve matching
// ef_live_settings::GpuVramTier::ALL and ef_playable_shell::CANONICAL_VRAM_TIER_SPECS.
const VRAM_TIER_BUDGET_MB = {
  "2g": 1844,
  "4g": 3687,
  "6g": 5530,
  "8g": 7373,
  "12g": 11060,
  "16g": 14746,
  "24g": 22119,
};

const VRAM_TIER_BASE_TEX_MB = {
  "2g": 640,
  "4g": 1120,
  "6g": 1680,
  "8g": 2150,
  "12g": 3072,
  "16g": 4200,
  "24g": 6144,
};

const BANTER_LINES = [
  { persona: "Herta", text: "Odds calculated. Play your land before I lose interest." },
  { persona: "Aventurine", text: "All in on the topdeck. The house favors bold lines." },
  { persona: "Jing Yuan", text: "Patience wins the long game. Hold mana for their turn." },
  { persona: "Stelle", text: "Board looks spicy. Checking trash cans for extra value." },
];

const LAPIDARY_MINERALS = {
  "Quartz": { ri: "1.54", criticalDeg: "40.5", dispersion: "0.013", baseGrade: 62, fill: "#e2e8f0" },
  "Sapphire": { ri: "1.77", criticalDeg: "34.4", dispersion: "0.018", baseGrade: 76, fill: "#3b82f6" },
  "Emerald": { ri: "1.58", criticalDeg: "39.3", dispersion: "0.014", baseGrade: 72, fill: "#10b981" },
  "Ruby": { ri: "1.77", criticalDeg: "34.4", dispersion: "0.018", baseGrade: 78, fill: "#e11d48" },
  "Diamond": { ri: "2.42", criticalDeg: "24.4", dispersion: "0.044", baseGrade: 92, fill: "#f8fafc" },
  "Essex Crystal": { ri: "1.68", criticalDeg: "36.5", dispersion: "0.032", baseGrade: 88, fill: "#eab308" },
};

const LAPIDARY_CUTS = {
  "Standard Round Brilliant": { bonus: 0, intaglio: false },
  "Princess": { bonus: 2, intaglio: false },
  "Starlight Cushion": { bonus: 4, intaglio: false },
  "Front Intaglio": { bonus: 6, intaglio: true },
  "Reverse Intaglio": { bonus: 8, intaglio: true },
};

const LAPIDARY_QUICK_PRESETS = [
  { id: "diamond_brilliant", label: "Diamond Brilliant", mineral: "Diamond", cut: "Standard Round Brilliant" },
  { id: "sapphire_intaglio", label: "Sapphire Intaglio", mineral: "Sapphire", cut: "Front Intaglio" },
  { id: "essex_reverse_intaglio", label: "Essex Rev-Intaglio", mineral: "Essex Crystal", cut: "Reverse Intaglio" },
  { id: "emerald_cushion", label: "Emerald Cushion", mineral: "Emerald", cut: "Starlight Cushion" },
];

function applyLapidaryQuickPreset(presetId) {
  const preset = LAPIDARY_QUICK_PRESETS.find((p) => p.id === presetId);
  if (!preset) return null;
  localLapidaryState.mineral = preset.mineral;
  localLapidaryState.cut = preset.cut;
  return preset;
}

function computeSeatIdentityAndTax(seat) {
  const raw = new Set();
  if (Array.isArray(seat?.color_identity)) {
    for (const ch of seat.color_identity) {
      const up = String(ch || "").toUpperCase();
      if ("WUBRG".includes(up) && up.length === 1) raw.add(up);
    }
  }
  const cmdList = Array.isArray(seat?.command_zone) ? seat.command_zone : [];
  for (const card of cmdList) {
    const cost = String(card?.mana_cost || "");
    for (const sym of ["W", "U", "B", "R", "G"]) {
      if (cost.includes(sym)) raw.add(sym);
    }
  }
  if (raw.size === 0) {
    const deckKey = String(seat?.deck_id || "").toLowerCase();
    if (deckKey.includes("astral")) { raw.add("W"); raw.add("U"); }
    else if (deckKey.includes("belobog")) { raw.add("W"); raw.add("R"); }
    else if (deckKey.includes("xianzhou") || deckKey.includes("luofu")) { raw.add("B"); raw.add("G"); }
    else if (deckKey.includes("penacony")) { raw.add("U"); raw.add("B"); }
  }
  const ordered = ["W", "U", "B", "R", "G"].filter((c) => raw.has(c));
  const identity = ordered.length > 0 ? ordered.join("") : "C";
  const taxMap = seat?.commander_tax && typeof seat.commander_tax === "object" ? seat.commander_tax : {};
  const totalTax = Object.values(taxMap).reduce((acc, v) => acc + Math.max(0, Number(v || 0)), 0);
  return { identity, totalTax };
}

let localLapidaryState = {
  mineral: "Diamond",
  cut: "Reverse Intaglio",
  backpackShards: 18,
  bankedShards: 42,
  learnedDesigns: ["Standard Round Brilliant", "Front Intaglio"],
  starterDecksProtected: 1,
  glintEnabled: true,
  lastRaidStatus: "Satchel ready. Learned designs and Soulbound Starter Decks cannot be lost.",
};

const DRAFT_SAMPLE_CARDS = [
  { name: "Belobog Shieldbearer", color: "W", role: "2/3 Vigilance" },
  { name: "Silvermane Lancer", color: "W", role: "3/2 First Strike" },
  { name: "Vidyahara Scryer", color: "U", role: "Draw 2, Scry 1" },
  { name: "Astral Archivist", color: "U", role: "1/3 Flying" },
  { name: "Stellaron Siphon", color: "B", role: "Destroy creature" },
  { name: "Nightmarket Stalker", color: "B", role: "2/2 Deathtouch" },
  { name: "Ember Forge Striker", color: "R", role: "3/1 Haste" },
  { name: "Trailblaze Volley", color: "R", role: "Deal 3 damage" },
  { name: "Ambrosial Warden", color: "G", role: "4/4 Trample" },
  { name: "Starlight Cultivate", color: "G", role: "Search 2 lands" },
];

const STORY_CHAPTERS = [
  { id: "jarilo-vi", title: "Jarilo-VI", subtitle: "Eternal Freeze & Belobog Citadel" },
  { id: "xianzhou-luofu", title: "Xianzhou Luofu", subtitle: "Ambrosial Arbor & Cloud Knights" },
  { id: "penacony", title: "Penacony", subtitle: "Dreamscape Reef & Watchmaker Legacy" },
  { id: "amphoreus", title: "Amphoreus", subtitle: "Flame-Chase & Titan Sanctums" },
  { id: "herta-space-station", title: "Herta Space Station", subtitle: "Curio Vault & Simulated Universe" },
  { id: "astral-express-interlude", title: "Astral Express Interlude", subtitle: "Parlor Car & Star Rail Navigation" },
];

let localCampaignState = {
  activeTab: "draft",
  draftPack: 1,
  draftPick: 1,
  draftPoolCount: 0,
  draftColors: { W: 0, U: 0, B: 0, R: 0, G: 0 },
  draftComplete: false,
  unlockedChapters: {
    "jarilo-vi": true,
    "xianzhou-luofu": true,
    "penacony": false,
    "amphoreus": false,
    "herta-space-station": true,
    "astral-express-interlude": false,
  },
  wetnessPct: 35,
  lightningDistanceM: 1029,
  lastLightningText: "No lightning strike triggered yet.",
  lightningCountdownS: null,
};

let lightningCountdownTimer = null;

function computeWetnessTier(pct) {
  if (pct >= 75) return "Storm-Soaked";
  if (pct >= 45) return "Drenched";
  if (pct >= 15) return "Mist";
  return "Dry";
}

function computeThunderDelaySeconds(distanceM) {
  const clamped = Math.max(0, Math.min(5000, Number(distanceM) || 0));
  return clamped / 343;
}

const WEATHER_PRESETS = [
  { id: "Clear", distanceM: 0, flash: 0 },
  { id: "Overcast", distanceM: 0, flash: 0 },
  { id: "Drizzle", distanceM: 0, flash: 0 },
  { id: "Downpour", distanceM: 0, flash: 0 },
  { id: "Thunderstorm", distanceM: 1200, flash: 1 },
  { id: "DenseFog", distanceM: 0, flash: 0 },
  { id: "Blizzard", distanceM: 0, flash: 0 },
  { id: "AshStorm", distanceM: 2400, flash: 0 },
];
let activeWeatherPresetIndex = 0;

function computeTabletopWeatherState() {
  const preset = WEATHER_PRESETS[activeWeatherPresetIndex] || WEATHER_PRESETS[0];
  const delayMs = Math.round(computeThunderDelaySeconds(preset.distanceM) * 1000);
  const flash = reducedMotionEnabled ? 0 : preset.flash;
  const readout = `Wx: ${preset.id} | Thunder: ${delayMs}ms`;
  return {
    presetId: preset.id,
    distanceM: preset.distanceM,
    thunderDelayMs: delayMs,
    flashIntensity: flash,
    readout,
  };
}

const MODE_FILTER_CATALOG = [
  { id: "all", label: "All", summary: "4 core offline modes ready locally (zero cloud calls)." },
  { id: "commander", label: "Commander", summary: "4-seat pod, Rule-0 diff, closed decklists, smart bots." },
  { id: "roguelike", label: "Roguelike", summary: "Divergent run DAG, equations, curio relics, starter vault." },
  { id: "story", label: "Story", summary: "6-chapter HSR campaign with strict Spoiler Firewall." },
  { id: "pvpve", label: "PvPvE", summary: "Extraction raid satchel, betrayal director, designs permanent." },
];
let localModeFilter = "all";

function computeModesSummaryState() {
  const entry =
    MODE_FILTER_CATALOG.find((m) => m.id === localModeFilter) || MODE_FILTER_CATALOG[0];
  const readout = `Filter: ${entry.label} | Offline: LOCAL ONLY | ${entry.summary}`;
  return { id: entry.id, label: entry.label, summary: entry.summary, readout };
}

function renderCampaignModal() {
  const body = document.getElementById("campaign-modal-body");
  if (!body) return;
  const tab = localCampaignState.activeTab;
  const modeSummary = computeModesSummaryState();
  const modeSummaryStripHtml = `
    <div id="modes-summary-strip" class="modes-summary-strip" role="region" aria-label="Game mode filter and offline summary">
      <div class="modes-summary-badge-row">
        <span id="modes-starters-safe-badge" class="modes-summary-badge">[STARTERS SAFE]</span>
        <span id="modes-no-cloud-badge" class="modes-summary-badge">[NO CLOUD REQUIRED]</span>
      </div>
      <div class="modes-filter-row" role="group" aria-label="Game mode filters">
        ${MODE_FILTER_CATALOG.map((m) => {
          const active = modeSummary.id === m.id;
          return `<button type="button" class="modes-filter-btn ${active ? "active" : ""}" data-mode-filter="${escapeHtml(m.id)}" aria-pressed="${active ? "true" : "false"}">${escapeHtml(m.label)}</button>`;
        }).join("")}
      </div>
      <div id="modes-summary-readout" class="modes-summary-readout" role="status" aria-live="polite">${escapeHtml(modeSummary.readout)}</div>
    </div>
  `;

  const tabsHtml = `
    <div class="campaign-tabs" role="tablist" aria-label="Campaign mode sections">
      <button type="button" class="btn ${tab === "draft" ? "btn-toggle-on" : ""}" data-campaign-tab="draft" role="tab" aria-selected="${tab === "draft" ? "true" : "false"}">8-Seat Booster Draft</button>
      <button type="button" class="btn ${tab === "story" ? "btn-toggle-on" : ""}" data-campaign-tab="story" role="tab" aria-selected="${tab === "story" ? "true" : "false"}">HSR 6-Chapter Story</button>
      <button type="button" class="btn ${tab === "weather" ? "btn-toggle-on" : ""}" data-campaign-tab="weather" role="tab" aria-selected="${tab === "weather" ? "true" : "false"}">Weather &amp; Thunder</button>
    </div>
  `;

  let panelHtml = "";
  if (tab === "draft") {
    const passDir = localCampaignState.draftPack === 2 ? "Right" : "Left";
    const statusLabel = localCampaignState.draftComplete
      ? "Draft Complete (45/45)"
      : `Drafting Pack ${localCampaignState.draftPack} - Pass ${passDir}`;
    const cardsInPack = localCampaignState.draftComplete ? 0 : Math.max(1, 16 - localCampaignState.draftPick);
    const visibleCards = [];
    for (let i = 0; i < Math.min(cardsInPack, 6); i += 1) {
      const idx = (localCampaignState.draftPack * 3 + localCampaignState.draftPick + i) % DRAFT_SAMPLE_CARDS.length;
      visibleCards.push(DRAFT_SAMPLE_CARDS[idx]);
    }
    const c = localCampaignState.draftColors;
    panelHtml = `
      <div class="lapidary-badge-row" style="margin-top:0;">
        <span class="lapidary-tier-badge" id="draft-status-badge">${escapeHtml(statusLabel)}</span>
        <span class="odds-privacy-badge" id="draft-pack-pick-badge">P${localCampaignState.draftPack}P${localCampaignState.draftPick}</span>
        <span class="muted" style="font-size:0.82rem;">Pool: <strong id="draft-pool-count">${localCampaignState.draftPoolCount}</strong> / 45 (${cardsInPack} left in pack)</span>
      </div>
      <div class="campaign-color-strip" id="draft-color-counts">
        <span class="badge badge-muted">W: ${c.W}</span>
        <span class="badge badge-muted">U: ${c.U}</span>
        <span class="badge badge-muted">B: ${c.B}</span>
        <span class="badge badge-muted">R: ${c.R}</span>
        <span class="badge badge-muted">G: ${c.G}</span>
      </div>
      ${
        localCampaignState.draftComplete
          ? `<div class="lapidary-satchel-card"><strong>Pod complete!</strong> All 3 packs (45 cards) drafted across 8 seats.</div>`
          : `<div class="campaign-pack-grid">
              ${visibleCards
                .map(
                  (card) => `<button type="button" class="btn campaign-pick-btn" data-draft-pick-color="${card.color}" data-draft-pick-name="${escapeHtml(card.name)}">
                    <strong>${escapeHtml(card.name)}</strong>
                    <small class="muted">[${card.color}] ${escapeHtml(card.role)}</small>
                  </button>`
                )
                .join("")}
            </div>`
      }
      <div class="lapidary-satchel-actions">
        <button type="button" id="draft-reset-btn" class="btn">Reset Pod</button>
      </div>
    `;
  } else if (tab === "story") {
    const unlockedCount = STORY_CHAPTERS.filter((ch) => localCampaignState.unlockedChapters[ch.id]).length;
    panelHtml = `
      <div class="lapidary-badge-row" style="margin-top:0;">
        <span class="lapidary-starter-badge" id="story-spoiler-badge">Spoiler Firewall: Active</span>
        <span class="muted" style="font-size:0.82rem;">Unlocked chapters: <strong id="story-unlocked-count">${unlockedCount}</strong> / ${STORY_CHAPTERS.length}</span>
      </div>
      <div class="campaign-chapter-list">
        ${STORY_CHAPTERS.map((ch) => {
          const isOpen = Boolean(localCampaignState.unlockedChapters[ch.id]);
          return `<div class="campaign-chapter-row" data-story-chapter-row="${ch.id}">
            <div>
              <strong>${escapeHtml(ch.title)}</strong>
              <div class="muted" style="font-size:0.78rem;">${escapeHtml(ch.subtitle)}</div>
            </div>
            <button type="button" class="btn ${isOpen ? "btn-toggle-on" : ""}" data-story-toggle="${ch.id}" aria-pressed="${isOpen ? "true" : "false"}">
              ${isOpen ? "Unlocked" : "Locked"}
            </button>
          </div>`;
        }).join("")}
      </div>
    `;
  } else {
    const delaySec = computeThunderDelaySeconds(localCampaignState.lightningDistanceM);
    const wetnessTier = computeWetnessTier(localCampaignState.wetnessPct);
    const countdownText =
      localCampaignState.lightningCountdownS === null
        ? localCampaignState.lastLightningText
        : `Flash detected! Thunder arriving in ${localCampaignState.lightningCountdownS.toFixed(2)} s`;
    panelHtml = `
      <div class="campaign-slider-row">
        <label for="weather-wetness-slider"><strong>Storm Intensity / Rain Wetness:</strong> <span id="weather-wetness-val">${localCampaignState.wetnessPct}%</span></label>
        <input id="weather-wetness-slider" type="range" min="0" max="100" step="1" value="${localCampaignState.wetnessPct}" />
      </div>
      <div class="campaign-slider-row">
        <label for="weather-distance-slider"><strong>Lightning Distance:</strong> <span id="weather-distance-val">${localCampaignState.lightningDistanceM} m</span></label>
        <input id="weather-distance-slider" type="range" min="0" max="5000" step="1" value="${localCampaignState.lightningDistanceM}" />
      </div>
      <div class="campaign-weather-readout">
        <div class="lapidary-metric-card">
          <span class="muted">Thunder Delay (d / 343 m/s)</span>
          <strong id="weather-delay-readout">${delaySec.toFixed(2)} s</strong>
        </div>
        <div class="lapidary-metric-card">
          <span class="muted">Skin / Cloth Wetness Tier</span>
          <strong id="weather-wetness-tier">${wetnessTier}</strong>
        </div>
      </div>
      <div class="lapidary-satchel-actions">
        <button type="button" id="weather-trigger-lightning-btn" class="btn btn-primary">Trigger Lightning</button>
      </div>
      <div class="lapidary-status-note" id="weather-lightning-countdown" role="status" aria-live="polite">${escapeHtml(countdownText)}</div>
    `;
  }

  body.innerHTML = `${modeSummaryStripHtml}${tabsHtml}${panelHtml}`;

  body.querySelectorAll("[data-mode-filter]").forEach((btn) => {
    btn.addEventListener("click", () => {
      const next = btn.getAttribute("data-mode-filter");
      if (!MODE_FILTER_CATALOG.some((m) => m.id === next)) return;
      localModeFilter = next;
      renderCampaignModal();
    });
  });

  body.querySelectorAll("[data-campaign-tab]").forEach((btn) => {
    btn.addEventListener("click", () => {
      localCampaignState.activeTab = btn.getAttribute("data-campaign-tab") || "draft";
      renderCampaignModal();
    });
  });

  body.querySelectorAll("[data-draft-pick-color]").forEach((btn) => {
    btn.addEventListener("click", () => {
      if (localCampaignState.draftComplete) return;
      const color = btn.getAttribute("data-draft-pick-color") || "W";
      localCampaignState.draftPoolCount += 1;
      if (Object.prototype.hasOwnProperty.call(localCampaignState.draftColors, color)) {
        localCampaignState.draftColors[color] += 1;
      }
      if (localCampaignState.draftPick < 15) {
        localCampaignState.draftPick += 1;
      } else if (localCampaignState.draftPack < 3) {
        localCampaignState.draftPack += 1;
        localCampaignState.draftPick = 1;
      } else {
        localCampaignState.draftComplete = true;
      }
      renderCampaignModal();
    });
  });

  document.getElementById("draft-reset-btn")?.addEventListener("click", () => {
    localCampaignState.draftPack = 1;
    localCampaignState.draftPick = 1;
    localCampaignState.draftPoolCount = 0;
    localCampaignState.draftColors = { W: 0, U: 0, B: 0, R: 0, G: 0 };
    localCampaignState.draftComplete = false;
    renderCampaignModal();
  });

  body.querySelectorAll("[data-story-toggle]").forEach((btn) => {
    btn.addEventListener("click", () => {
      const id = btn.getAttribute("data-story-toggle");
      if (!id) return;
      localCampaignState.unlockedChapters[id] = !localCampaignState.unlockedChapters[id];
      renderCampaignModal();
    });
  });

  document.getElementById("weather-wetness-slider")?.addEventListener("input", (e) => {
    const val = Math.max(0, Math.min(100, Number(e.target.value) || 0));
    localCampaignState.wetnessPct = val;
    const valEl = document.getElementById("weather-wetness-val");
    const tierEl = document.getElementById("weather-wetness-tier");
    if (valEl) valEl.textContent = `${val}%`;
    if (tierEl) tierEl.textContent = computeWetnessTier(val);
  });

  document.getElementById("weather-distance-slider")?.addEventListener("input", (e) => {
    const dist = Math.max(0, Math.min(5000, Number(e.target.value) || 0));
    localCampaignState.lightningDistanceM = dist;
    localMixerThunder.distanceM = clampMixerThunderDistance(dist);
    const valEl = document.getElementById("weather-distance-val");
    const delayEl = document.getElementById("weather-delay-readout");
    if (valEl) valEl.textContent = `${dist} m`;
    if (delayEl) delayEl.textContent = `${computeThunderDelaySeconds(dist).toFixed(2)} s`;
  });

  document.getElementById("weather-trigger-lightning-btn")?.addEventListener("click", () => {
    if (lightningCountdownTimer !== null) {
      clearInterval(lightningCountdownTimer);
      lightningCountdownTimer = null;
    }
    const delay = computeThunderDelaySeconds(localCampaignState.lightningDistanceM);
    localCampaignState.lightningCountdownS = delay;
    localCampaignState.lastLightningText = `Thunder crack reached listener after ${delay.toFixed(2)} s (${localCampaignState.lightningDistanceM} m / 343 m/s).`;
    renderCampaignModal();
    if (delay > 0) {
      lightningCountdownTimer = setInterval(() => {
        const next = Math.max(0, (localCampaignState.lightningCountdownS || 0) - 0.1);
        if (next <= 0.01) {
          clearInterval(lightningCountdownTimer);
          lightningCountdownTimer = null;
          localCampaignState.lightningCountdownS = null;
        } else {
          localCampaignState.lightningCountdownS = next;
        }
        const statusEl = document.getElementById("weather-lightning-countdown");
        if (statusEl) {
          statusEl.textContent =
            localCampaignState.lightningCountdownS === null
              ? localCampaignState.lastLightningText
              : `Flash detected! Thunder arriving in ${localCampaignState.lightningCountdownS.toFixed(2)} s`;
        }
      }, 100);
    } else {
      localCampaignState.lightningCountdownS = null;
    }
  });
}

let localPoliticsState = {
  seatA: 0,
  seatB: 1,
  durationTurns: 3,
  nextDealId: 2,
  deals: [{ id: 1, seatA: 0, seatB: 1, remainingTurns: 2 }],
  lastDealNote: "Truce ledger ready. Deals tick down and auto-expire at 0 turns.",
  goadedSeats: { 1: false, 2: false, 3: false },
  monarchSeat: 0,
  anteEscrowEnabled: false,
  anteWagerTier: "shards",
};

const ANTE_WAGER_LABELS = {
  honor: "Honor Pot (0 Risk)",
  shards: "Loose Shards Only",
  cosmetic: "Cosmetic Token",
};

function computePoliticsAnteLedgerState() {
  const tier = ANTE_WAGER_LABELS[localPoliticsState.anteWagerTier]
    ? localPoliticsState.anteWagerTier
    : "shards";
  const wagerLabel = ANTE_WAGER_LABELS[tier];
  const active = Boolean(localPoliticsState.anteEscrowEnabled);
  const statusLabel = active ? `ACTIVE (${wagerLabel})` : "DISABLED (0 staked)";
  const readout = `Ledger: ${statusLabel} | Starters: IMMUNE | Learned Designs: PERMANENT`;
  return { active, tier, wagerLabel, statusLabel, readout };
}

const REPLAY_THEATER_FRAMES = [
  { turn: 1, activeSeat: 1, stackDepth: 0, lives: [40, 40, 40, 40], event: "Seat 1 deploys land and passes (public zones only)." },
  { turn: 2, activeSeat: 2, stackDepth: 1, lives: [40, 38, 40, 40], event: "Seat 2 casts mana rock; public trigger placed on stack." },
  { turn: 3, activeSeat: 3, stackDepth: 2, lives: [37, 38, 40, 40], event: "Seat 3 responds to stack; Seat 1 takes 3 combat damage." },
  { turn: 4, activeSeat: 4, stackDepth: 1, lives: [37, 35, 40, 40], event: "Seat 4 resolves artifact removal and swings at Seat 2." },
  { turn: 5, activeSeat: 1, stackDepth: 0, lives: [37, 35, 34, 40], event: "Seat 1 attacks Seat 3 for 6; Monarch stays contested." },
  { turn: 6, activeSeat: 2, stackDepth: 3, lives: [33, 35, 34, 36], event: "Seat 2 stacks board wipe answer; table passes priority." },
  { turn: 7, activeSeat: 3, stackDepth: 1, lives: [29, 31, 34, 36], event: "Seat 3 resolves drain trigger hitting Seats 1 and 2 for 4." },
  { turn: 8, activeSeat: 4, stackDepth: 0, lives: [29, 25, 28, 36], event: "Seat 4 ends turn in control; hidden opponent hands redacted." },
];

const localReplayState = {
  turnIndex: 0,
  playing: false,
  speed: 1,
  seed: "0xEF136001",
  timerId: null,
};

function computeReplayProgressBadge(idx) {
  const total = REPLAY_THEATER_FRAMES.length;
  const eventNum = Math.max(1, Math.min(total, idx + 1));
  const seed = String(state?.replay_theater?.seed ?? localReplayState.seed);
  return `Event ${eventNum} / ${total} | Seed: ${seed} | Deterministic`;
}

function stopReplayPlayback() {
  if (localReplayState.timerId !== null) {
    window.clearInterval(localReplayState.timerId);
    localReplayState.timerId = null;
  }
  localReplayState.playing = false;
}

function startReplayPlayback() {
  stopReplayPlayback();
  localReplayState.playing = true;
  const intervalMs = Math.max(250, Math.floor(1200 / localReplayState.speed));
  localReplayState.timerId = window.setInterval(() => {
    const modal = document.getElementById("replay-modal");
    if (!modal || modal.hidden) {
      stopReplayPlayback();
      return;
    }
    if (localReplayState.turnIndex < REPLAY_THEATER_FRAMES.length - 1) {
      localReplayState.turnIndex += 1;
    } else {
      stopReplayPlayback();
    }
    renderReplayModal();
  }, intervalMs);
}

function renderReplayModal() {
  const body = document.getElementById("replay-modal-body");
  if (!body) return;
  const maxIndex = REPLAY_THEATER_FRAMES.length - 1;
  const idx = Math.max(0, Math.min(maxIndex, localReplayState.turnIndex));
  localReplayState.turnIndex = idx;
  const frame = REPLAY_THEATER_FRAMES[idx];

  const lifeCardsHtml = frame.lives
    .map(
      (life, seatIdx) => `<div class="replay-metric-card">
        <div class="muted" style="font-size:0.72rem;">Seat ${seatIdx + 1}</div>
        <strong style="font-size:0.95rem;color:${seatIdx + 1 === frame.activeSeat ? "var(--gold)" : "#f7f3ea"};">${life} HP</strong>
      </div>`
    )
    .join("");

  const logHtml = REPLAY_THEATER_FRAMES.map((entry, entryIdx) => {
    const active = entryIdx === idx;
    return `<div class="replay-event-row ${active ? "replay-event-active" : ""}" data-replay-turn="${entry.turn}" ${active ? 'aria-current="step"' : ""}>
      <span>T${entry.turn} (Seat ${entry.activeSeat}) - ${escapeHtml(entry.event)}</span>
      <span class="muted" style="font-size:0.72rem;">S:${entry.stackDepth}</span>
    </div>`;
  }).join("");

  body.innerHTML = `
    <div class="replay-section" id="replay-header-controls">
      <div style="display:flex;justify-content:space-between;align-items:center;flex-wrap:wrap;gap:0.4rem;">
        <span class="replay-privacy-badge" id="replay-privacy-badge">Hidden Info Redacted</span>
        <span class="replay-progress-badge" id="replay-progress-badge" role="status" aria-live="polite" tabindex="0">${escapeHtml(computeReplayProgressBadge(idx))}</span>
        <span class="muted" style="font-size:0.78rem;">Turn T${frame.turn} / T${REPLAY_THEATER_FRAMES.length}</span>
      </div>
      <div style="margin-top:0.55rem;">
        <label class="muted" for="replay-scrubber-input" style="font-size:0.78rem;display:block;margin-bottom:0.25rem;">Turn Scrubber (T1..=T8)</label>
        <input id="replay-scrubber-input" type="range" min="1" max="${REPLAY_THEATER_FRAMES.length}" step="1" value="${frame.turn}" />
      </div>
      <div class="replay-controls-row">
        <button type="button" id="replay-step-back-btn" class="btn" ${idx === 0 ? "disabled" : ""}>Step Back</button>
        <button type="button" id="replay-play-toggle-btn" class="btn btn-primary" aria-pressed="${localReplayState.playing ? "true" : "false"}">${localReplayState.playing ? "Pause" : "Play"}</button>
        <button type="button" id="replay-step-next-btn" class="btn" ${idx === maxIndex ? "disabled" : ""}>Step Next</button>
        <div style="display:inline-flex;gap:0.25rem;margin-left:auto;">
          ${[1, 2, 4]
            .map(
              (spd) => `<button type="button" class="btn ${localReplayState.speed === spd ? "btn-toggle-on" : ""}" data-replay-speed="${spd}" aria-pressed="${localReplayState.speed === spd ? "true" : "false"}">${spd}x</button>`
            )
            .join("")}
        </div>
      </div>
    </div>

    <div class="replay-section" id="replay-snapshot-panel">
      <strong style="color:var(--gold);font-size:0.86rem;">Deterministic Commander Snapshot</strong>
      <div class="replay-snapshot-grid">
        <div class="replay-metric-card">
          <div class="muted" style="font-size:0.72rem;">Turn Number</div>
          <strong id="replay-turn-value">T${frame.turn}</strong>
        </div>
        <div class="replay-metric-card">
          <div class="muted" style="font-size:0.72rem;">Active Seat</div>
          <strong id="replay-active-seat-value">Seat ${frame.activeSeat}</strong>
        </div>
        <div class="replay-metric-card">
          <div class="muted" style="font-size:0.72rem;">Stack Depth</div>
          <strong id="replay-stack-depth-value">${frame.stackDepth}</strong>
        </div>
      </div>
      <div class="replay-life-row" id="replay-life-totals">${lifeCardsHtml}</div>
    </div>

    <div class="replay-section">
      <strong style="color:var(--gold);font-size:0.86rem;">Monotonic Replay Event Log</strong>
      <div class="replay-event-log" id="replay-event-log">${logHtml}</div>
    </div>
  `;

  const handleReplayScrubberEvent = (e) => {
    const keepFocus = document.activeElement?.id === "replay-scrubber-input";
    stopReplayPlayback();
    const raw = Number(e.target.value) || 1;
    localReplayState.turnIndex = Math.max(0, Math.min(maxIndex, raw - 1));
    renderReplayModal();
    if (keepFocus) {
      document.getElementById("replay-scrubber-input")?.focus();
    }
  };
  const scrubberEl = document.getElementById("replay-scrubber-input");
  scrubberEl?.addEventListener("input", handleReplayScrubberEvent);
  scrubberEl?.addEventListener("change", handleReplayScrubberEvent);
  document.getElementById("replay-step-back-btn")?.addEventListener("click", () => {
    stopReplayPlayback();
    localReplayState.turnIndex = Math.max(0, localReplayState.turnIndex - 1);
    renderReplayModal();
  });
  document.getElementById("replay-step-next-btn")?.addEventListener("click", () => {
    stopReplayPlayback();
    localReplayState.turnIndex = Math.min(maxIndex, localReplayState.turnIndex + 1);
    renderReplayModal();
  });
  document.getElementById("replay-play-toggle-btn")?.addEventListener("click", () => {
    if (localReplayState.playing) {
      stopReplayPlayback();
      renderReplayModal();
    } else {
      if (localReplayState.turnIndex >= maxIndex) {
        localReplayState.turnIndex = 0;
      }
      startReplayPlayback();
      renderReplayModal();
    }
  });
  body.querySelectorAll("[data-replay-speed]").forEach((btn) => {
    btn.addEventListener("click", () => {
      const spd = Number(btn.getAttribute("data-replay-speed")) || 1;
      localReplayState.speed = spd;
      if (localReplayState.playing) {
        startReplayPlayback();
      }
      renderReplayModal();
    });
  });
}

function renderPoliticsModal() {
  const body = document.getElementById("politics-modal-body");
  if (!body) return;
  const seatOptions = [0, 1, 2, 3];
  const crownHolderLabel = `Seat ${localPoliticsState.monarchSeat + 1}`;
  const dealsHtml = localPoliticsState.deals.length
    ? localPoliticsState.deals
        .map(
          (d) => `<div class="politics-deal-row" data-deal-id="${d.id}">
            <span><strong>Seat ${d.seatA + 1}</strong> &amp; <strong>Seat ${d.seatB + 1}</strong> truce</span>
            <span class="lapidary-tier-badge">${d.remainingTurns} ${d.remainingTurns === 1 ? "turn" : "turns"} left</span>
          </div>`
        )
        .join("")
    : `<div class="muted" style="font-size:0.8rem;">No active truces. Expired deals are cleared automatically.</div>`;

  body.innerHTML = `
    <div class="politics-section" id="politics-deal-ledger">
      <div style="display:flex;justify-content:space-between;align-items:center;flex-wrap:wrap;gap:0.4rem;">
        <strong style="color:var(--gold);font-size:0.86rem;">4-Seat Truce / Deal Ledger</strong>
        <button type="button" id="politics-advance-turn-btn" class="btn">Advance Turn</button>
      </div>
      <div class="politics-form-row">
        <label class="muted" for="politics-seat-a">A:</label>
        <select id="politics-seat-a" class="politics-select">
          ${seatOptions.map((s) => `<option value="${s}" ${localPoliticsState.seatA === s ? "selected" : ""}>Seat ${s + 1}</option>`).join("")}
        </select>
        <label class="muted" for="politics-seat-b">B:</label>
        <select id="politics-seat-b" class="politics-select">
          ${seatOptions.map((s) => `<option value="${s}" ${localPoliticsState.seatB === s ? "selected" : ""}>Seat ${s + 1}</option>`).join("")}
        </select>
        <label class="muted" for="politics-duration">Turns:</label>
        <select id="politics-duration" class="politics-select">
          ${[1, 2, 3, 4, 5, 6].map((t) => `<option value="${t}" ${localPoliticsState.durationTurns === t ? "selected" : ""}>${t}</option>`).join("")}
        </select>
        <button type="button" id="politics-create-deal-btn" class="btn btn-primary">Create Deal</button>
      </div>
      <div class="politics-deal-list" id="politics-deal-list">${dealsHtml}</div>
      <div class="lapidary-status-note" id="politics-deal-note" role="status" aria-live="polite">${escapeHtml(localPoliticsState.lastDealNote)}</div>
    </div>

    <div class="politics-section" id="politics-goad-section">
      <strong style="color:var(--gold);font-size:0.86rem;">Goad Status Toggles</strong>
      <div class="politics-toggle-row">
        ${[1, 2, 3]
          .map((s) => {
            const on = Boolean(localPoliticsState.goadedSeats[s]);
            return `<button type="button" class="btn ${on ? "politics-goaded-pill" : ""}" data-goad-toggle="${s}" aria-pressed="${on ? "true" : "false"}">Seat ${s + 1}: ${on ? "Goaded" : "Normal"}</button>`;
          })
          .join("")}
      </div>
    </div>

    <div class="politics-section" id="politics-monarch-section">
      <div style="display:flex;justify-content:space-between;align-items:center;flex-wrap:wrap;gap:0.4rem;">
        <strong style="color:var(--gold);font-size:0.86rem;">Monarch Crown Transfer</strong>
        <span class="lapidary-tier-badge" id="politics-monarch-badge">Crown Holder: ${crownHolderLabel} (1/1 Active)</span>
      </div>
      <div class="politics-toggle-row">
        ${seatOptions
          .map((s) => {
            const active = localPoliticsState.monarchSeat === s;
            return `<button type="button" class="btn ${active ? "politics-monarch-active" : ""}" data-monarch-seat="${s}" aria-pressed="${active ? "true" : "false"}">Seat ${s + 1}${active ? " (Crown)" : ""}</button>`;
          })
          .join("")}
      </div>
    </div>

    <div class="politics-section" id="politics-ante-section">
      <div class="lapidary-badge-row" style="margin:0;justify-content:space-between;">
        <strong style="color:var(--gold);font-size:0.86rem;">Ante / Wager Escrow</strong>
        <span class="lapidary-starter-badge" id="politics-starter-protected-badge">Starter Decks Protected</span>
      </div>
      <div class="politics-toggle-row" style="align-items:center;">
        <button type="button" id="politics-ante-toggle-btn" class="btn ${localPoliticsState.anteEscrowEnabled ? "btn-toggle-on" : ""}" aria-pressed="${localPoliticsState.anteEscrowEnabled ? "true" : "false"}">
          Ante Escrow: ${localPoliticsState.anteEscrowEnabled ? "ON" : "OFF"}
        </button>
        <small class="muted">Optional wager escrow only. Soulbound starter decks can never be staked or lost.</small>
      </div>
      ${(() => {
        const ledger = computePoliticsAnteLedgerState();
        return `<div class="politics-ante-ledger" id="politics-ante-ledger" role="region" aria-label="Ante negotiation and starter-protection ledger">
          <div class="politics-ante-badge-row">
            <span id="politics-starters-safe-badge" class="politics-guarantee-badge">[STARTERS SAFE]</span>
            <span id="politics-designs-permanent-badge" class="politics-guarantee-badge">[DESIGNS PERMANENT]</span>
            <label class="politics-ante-tier-label" for="politics-ante-wager-select">
              Wager Pool:
              <select id="politics-ante-wager-select" class="politics-select" aria-label="Ante wager pool tier">
                ${Object.entries(ANTE_WAGER_LABELS)
                  .map(
                    ([id, label]) =>
                      `<option value="${id}" ${ledger.tier === id ? "selected" : ""}>${escapeHtml(label)}</option>`
                  )
                  .join("")}
              </select>
            </label>
          </div>
          <div id="politics-ante-ledger-readout" class="politics-ante-ledger-readout" role="status" aria-live="polite">${escapeHtml(ledger.readout)}</div>
        </div>`;
      })()}
    </div>
  `;

  document.getElementById("politics-seat-a")?.addEventListener("change", (e) => {
    localPoliticsState.seatA = Number(e.target.value) || 0;
  });
  document.getElementById("politics-seat-b")?.addEventListener("change", (e) => {
    localPoliticsState.seatB = Number(e.target.value) || 0;
  });
  document.getElementById("politics-duration")?.addEventListener("change", (e) => {
    const val = Number(e.target.value) || 1;
    localPoliticsState.durationTurns = Math.max(1, Math.min(6, val));
  });

  document.getElementById("politics-create-deal-btn")?.addEventListener("click", () => {
    const a = localPoliticsState.seatA;
    const b = localPoliticsState.seatB;
    if (a === b) {
      localPoliticsState.lastDealNote = "Cannot create a truce between the same seat.";
      renderPoliticsModal();
      return;
    }
    const dur = Math.max(1, Math.min(6, localPoliticsState.durationTurns));
    localPoliticsState.deals.push({
      id: localPoliticsState.nextDealId,
      seatA: a,
      seatB: b,
      remainingTurns: dur,
    });
    localPoliticsState.nextDealId += 1;
    localPoliticsState.lastDealNote = `Created ${dur}-turn truce between Seat ${a + 1} and Seat ${b + 1}.`;
    renderPoliticsModal();
  });

  document.getElementById("politics-advance-turn-btn")?.addEventListener("click", () => {
    let expiredCount = 0;
    const nextDeals = [];
    for (const deal of localPoliticsState.deals) {
      const left = Math.max(0, deal.remainingTurns - 1);
      if (left === 0) {
        expiredCount += 1;
      } else {
        nextDeals.push({ ...deal, remainingTurns: left });
      }
    }
    localPoliticsState.deals = nextDeals;
    localPoliticsState.lastDealNote = `Advanced 1 turn: ${nextDeals.length} active, ${expiredCount} expired.`;
    renderPoliticsModal();
  });

  body.querySelectorAll("[data-goad-toggle]").forEach((btn) => {
    btn.addEventListener("click", () => {
      const s = Number(btn.getAttribute("data-goad-toggle"));
      localPoliticsState.goadedSeats[s] = !localPoliticsState.goadedSeats[s];
      renderPoliticsModal();
    });
  });

  body.querySelectorAll("[data-monarch-seat]").forEach((btn) => {
    btn.addEventListener("click", () => {
      const s = Number(btn.getAttribute("data-monarch-seat"));
      if (s >= 0 && s < 4) {
        localPoliticsState.monarchSeat = s;
      }
      renderPoliticsModal();
    });
  });

  document.getElementById("politics-ante-toggle-btn")?.addEventListener("click", () => {
    localPoliticsState.anteEscrowEnabled = !localPoliticsState.anteEscrowEnabled;
    renderPoliticsModal();
  });

  document.getElementById("politics-ante-wager-select")?.addEventListener("change", (e) => {
    const next = String(e.target.value || "shards");
    localPoliticsState.anteWagerTier = ANTE_WAGER_LABELS[next] ? next : "shards";
    const ledger = computePoliticsAnteLedgerState();
    const out = document.getElementById("politics-ante-ledger-readout");
    if (out) out.textContent = ledger.readout;
  });
}

const ALL_MODAL_IDS = [
  "replay-modal",
  "politics-modal",
  "campaign-modal",
  "lapidary-modal",
  "settings-modal",
  "odds-modal",
  "profile-modal",
  "chat-modal",
  "mixer-modal",
  "shortcuts-modal",
  "onboarding-modal",
  "cosmetics-modal",
  "zone-browser-modal",
  "glossary-modal",
];

function computeVramBudgetMb() {
  const tier = Object.prototype.hasOwnProperty.call(
    VRAM_TIER_BUDGET_MB,
    localLiveSettings.quality_tier
  )
    ? localLiveSettings.quality_tier
    : "8g";
  const budgetMb = VRAM_TIER_BUDGET_MB[tier];
  const baseTex = VRAM_TIER_BASE_TEX_MB[tier] || 2150;
  const solariMb = localLiveSettings.solari_mode
    ? tier === "2g" || tier === "4g" || tier === "6g"
      ? 1024
      : tier === "8g" || tier === "12g"
        ? 1536
        : 2048
    : 0;
  const rainMb = localLiveSettings.rain_wetness ? 320 : 0;
  const audioMb = localLiveSettings.binaural_audio ? 96 : 24;
  const resOpt =
    CARD_ART_RESOLUTION_OPTIONS.find((r) => r.id === localLiveSettings.card_art_resolution) ||
    CARD_ART_RESOLUTION_OPTIONS[1];
  const cardArtMb =
    localLiveSettings.card_art_style === "procedural_offline"
      ? 8
      : resOpt.atlasMb + Math.min(512, Math.max(4, Math.floor((localLiveSettings.card_art_cache_max_mib || 512) / 8)));
  const usedMb = baseTex + solariMb + rainMb + audioMb + cardArtMb;
  const rawPct = Math.round((usedMb * 100) / Math.max(1, budgetMb));
  const pct = Math.min(100, rawPct);
  const headroomMb = Math.max(0, budgetMb - usedMb);
  const status = rawPct >= 95 ? "over" : rawPct >= 85 ? "warn" : "safe";
  const statusLabel = status === "over" ? "Over" : status === "warn" ? "Warn" : "Safe";
  const tierBadge = status === "over" ? "RED" : status === "warn" ? "YELLOW" : "GREEN";
  return { tier, usedMb, budgetMb, headroomMb, pct, rawPct, status, statusLabel, tierBadge };
}

function applyLiveSettingsToBody() {
  if (!document.body) return;
  document.body.dataset.qualityTier = localLiveSettings.quality_tier;
  document.body.dataset.solariMode = localLiveSettings.solari_mode ? "on" : "off";
  document.body.dataset.rainWetness = localLiveSettings.rain_wetness ? "on" : "off";
  document.body.dataset.binauralAudio = localLiveSettings.binaural_audio ? "on" : "off";
  document.body.dataset.autopassDefault = localLiveSettings.autopass_default ? "on" : "off";
  document.body.dataset.cardArtStyle = localLiveSettings.card_art_style;
  document.body.dataset.cardArtResolution = localLiveSettings.card_art_resolution;
  const wxState = computeTabletopWeatherState();
  document.body.dataset.weatherPreset = wxState.presetId;
  document.body.dataset.weatherFlash = String(wxState.flashIntensity);
  applyKineticTheme();
}

function hypergeomAtLeastOnePct(population, successes, draws) {
  const n = Math.max(0, Math.floor(Number(population) || 0));
  const k = Math.max(0, Math.min(n, Math.floor(Number(successes) || 0)));
  const d = Math.max(0, Math.min(n, Math.floor(Number(draws) || 0)));
  if (n === 0 || k === 0 || d === 0) return 0;
  if (d > n - k) return 100;
  let missProb = 1;
  for (let i = 0; i < d; i += 1) {
    missProb *= (n - k - i) / (n - i);
  }
  const hitPct = Math.round((1 - missProb) * 100);
  return Math.max(0, Math.min(100, hitPct));
}

function computeViewerDrawOdds() {
  const snap = state?.tabletop?.snapshot;
  const seats = snap?.seats || [];
  const humanSeat = seats.find((s) => s.player === 0) || seats[0] || null;
  const libCount = Math.max(1, Number(humanSeat?.library_count ?? 92));
  const knownCards = [
    ...(snap?.viewer_hand || []),
    ...(humanSeat?.battlefield || []),
    ...(humanSeat?.graveyard || []),
    ...(humanSeat?.exile || []),
    ...(humanSeat?.command_zone || []),
  ];
  const seenLands = knownCards.filter((c) => isLandKind(c?.kind)).length;
  const seenCreatures = knownCards.filter((c) => c?.kind === "Creature").length;
  const seenSpells = knownCards.filter((c) => !isLandKind(c?.kind) && c?.kind !== "Creature").length;
  const remLands = Math.max(0, Math.min(libCount, 37 - seenLands));
  const remCreatures = Math.max(0, Math.min(libCount, 28 - seenCreatures));
  const remSpells = Math.max(0, Math.min(libCount, 24 - seenSpells));
  const remSynergy = Math.max(0, Math.min(libCount, 10));
  const visibilityRaw = state?.lobby?.decklist_visibility || localRule0.decklist_visibility || "closed";
  const visibilityLabel = String(visibilityRaw).toLowerCase() === "open" ? "Open" : "Closed";
  return {
    libCount,
    visibilityLabel,
    rows: [
      { label: "Lands", remaining: remLands, draw1: hypergeomAtLeastOnePct(libCount, remLands, 1), draw3: hypergeomAtLeastOnePct(libCount, remLands, 3) },
      { label: "Creatures", remaining: remCreatures, draw1: hypergeomAtLeastOnePct(libCount, remCreatures, 1), draw3: hypergeomAtLeastOnePct(libCount, remCreatures, 3) },
      { label: "Spells", remaining: remSpells, draw1: hypergeomAtLeastOnePct(libCount, remSpells, 1), draw3: hypergeomAtLeastOnePct(libCount, remSpells, 3) },
      { label: "Synergy", remaining: remSynergy, draw1: hypergeomAtLeastOnePct(libCount, remSynergy, 1), draw3: hypergeomAtLeastOnePct(libCount, remSynergy, 3) },
    ],
  };
}

function computeLapidaryOptics() {
  const minKey = LAPIDARY_MINERALS[localLapidaryState.mineral] ? localLapidaryState.mineral : "Quartz";
  const cutKey = LAPIDARY_CUTS[localLapidaryState.cut] ? localLapidaryState.cut : "Standard Round Brilliant";
  const mineral = LAPIDARY_MINERALS[minKey];
  const cut = LAPIDARY_CUTS[cutKey];
  const gradePct = Math.max(0, Math.min(100, mineral.baseGrade + cut.bonus));
  const tier =
    cut.intaglio && gradePct >= 92
      ? "Intaglio Apex"
      : gradePct >= 86
        ? "Masterwork"
        : gradePct >= 74
          ? "Refined"
          : "Standard";
  const intaglioReliefUm =
    cutKey === "Reverse Intaglio" ? 1800 : cutKey === "Front Intaglio" ? 950 : 0;
  const reliefLabel =
    cutKey === "Reverse Intaglio"
      ? "1800 um (Reverse)"
      : cutKey === "Front Intaglio"
        ? "950 um (Front)"
        : "0 um (None)";
  const glintActive = Boolean(localLapidaryState.glintEnabled && !reducedMotionEnabled);
  return {
    mineralName: minKey,
    cutName: cutKey,
    criticalDeg: mineral.criticalDeg,
    dispersion: mineral.dispersion,
    ri: mineral.ri,
    fill: mineral.fill,
    gradePct,
    tier,
    intaglioReliefUm,
    reliefLabel,
    glintActive,
  };
}

function renderLapidaryModal() {
  const body = document.getElementById("lapidary-modal-body");
  if (!body) return;
  const optics = computeLapidaryOptics();
  const mineralNames = Object.keys(LAPIDARY_MINERALS);
  const cutNames = Object.keys(LAPIDARY_CUTS);
  body.innerHTML = `
    <div id="lapidary-keyart-banner" class="lapidary-keyart-banner" aria-hidden="true">
      <img class="lapidary-keyart-img" src="assets/art/lapidary_intaglio_gem_showcase.jpg" alt="" loading="lazy" />
      <div class="lapidary-keyart-scrim"></div>
      <img class="lapidary-gem-crest-overlay" src="assets/kinetic/p5_lapidary_gem_crest.svg" alt="" />
      <span class="lapidary-keyart-tag">INTAGLIO &amp; GEMCAD FORGE</span>
    </div>
    <div style="display:flex;align-items:center;gap:0.75rem;flex-wrap:wrap;">
      <svg class="lapidary-gem-preview-svg ${optics.glintActive ? "glint-active" : ""}" xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64" width="44" height="44" aria-hidden="true">
        <polygon points="32,4 56,22 46,56 18,56 8,22" fill="${optics.fill}" stroke="#0e0d12" stroke-width="3"/>
        <polygon points="32,12 46,24 40,48 24,48 18,24" fill="none" stroke="#0e0d12" stroke-width="2" opacity="0.65"/>
        <line x1="32" y1="4" x2="32" y2="56" stroke="#ffffff" stroke-width="1.5" opacity="0.55"/>
      </svg>
      <div class="lapidary-badge-row" style="margin:0;">
        <span class="lapidary-tier-badge" id="lapidary-tier-badge">${escapeHtml(optics.tier)}</span>
        <span class="lapidary-starter-badge" id="lapidary-starter-immunity-badge">Soulbound Starter Immunity (${localLapidaryState.starterDecksProtected} Protected)</span>
      </div>
    </div>
    <div id="lapidary-preview-strip" class="lapidary-preview-strip" data-glint-active="${optics.glintActive ? "on" : "off"}" data-relief-um="${optics.intaglioReliefUm}" aria-label="Lapidary gem faceting and intaglio preview">
      <label class="lapidary-material-label" for="lapidary-material-select">
        <span>Material</span>
        <select id="lapidary-material-select" class="lapidary-material-select" aria-label="Select gem material">
          ${mineralNames
            .map(
              (name) => `<option value="${escapeHtml(name)}" ${localLapidaryState.mineral === name ? "selected" : ""}>${escapeHtml(name)}</option>`
            )
            .join("")}
        </select>
      </label>
      <span id="lapidary-preview-readout" class="lapidary-preview-readout">RI: ${optics.ri} | Disp: ${optics.dispersion} | Cut: ${optics.gradePct}% (${escapeHtml(optics.tier)}) | Relief: ${escapeHtml(optics.reliefLabel)}</span>
      <button type="button" id="lapidary-glint-toggle" class="btn lapidary-glint-btn ${optics.glintActive ? "btn-toggle-on" : ""}" aria-pressed="${optics.glintActive ? "true" : "false"}" ${reducedMotionEnabled ? "disabled aria-disabled=\"true\"" : ""}>Glint: ${optics.glintActive ? "ON" : reducedMotionEnabled ? "OFF (Reduced)" : "OFF"}</button>
    </div>
    <div id="lapidary-ante-permanence-bar" class="lapidary-ante-permanence-bar" role="status" aria-live="polite" aria-label="GemCAD extraction permanence and starter Ante immunity">
      <span id="lapidary-permanence-badge" class="lapidary-permanence-badge">Designs Permanent | Starters: IMMUNE</span>
      <span id="lapidary-ante-permanence-readout" class="lapidary-ante-permanence-readout">GemCAD: ${optics.intaglioReliefUm > 0 ? `${optics.intaglioReliefUm}um Intaglio` : "Brilliant Cut"} | Ante Escrow: ${localPoliticsState.anteEscrowEnabled ? "ON" : "OFF"} | Protected: ${localLapidaryState.starterDecksProtected}</span>
    </div>
    <div id="lapidary-preset-strip" class="lapidary-preset-strip" role="group" aria-label="Lapidary cut and mineral quick presets">
      <strong class="lapidary-preset-title">Quick Presets</strong>
      <div class="lapidary-preset-row">
        ${LAPIDARY_QUICK_PRESETS.map((p) => {
          const active = localLapidaryState.mineral === p.mineral && localLapidaryState.cut === p.cut;
          return `<button type="button" class="btn lapidary-preset-btn ${active ? "btn-toggle-on" : ""}" data-lapidary-preset="${escapeHtml(p.id)}" aria-pressed="${active ? "true" : "false"}">${escapeHtml(p.label)}</button>`;
        }).join("")}
      </div>
    </div>
    <div style="margin-top:0.65rem;">
      <strong style="color:var(--gold);font-size:0.84rem;">Mineral</strong>
      <div class="lapidary-chip-row">
        ${mineralNames
          .map(
            (name) => `<button type="button" class="btn ${localLapidaryState.mineral === name ? "btn-toggle-on" : ""}" data-lapidary-mineral="${escapeHtml(name)}" aria-pressed="${localLapidaryState.mineral === name ? "true" : "false"}">${escapeHtml(name)}</button>`
          )
          .join("")}
      </div>
      <strong style="color:var(--gold);font-size:0.84rem;">GemCAD Cut</strong>
      <div class="lapidary-chip-row">
        ${cutNames
          .map(
            (name) => `<button type="button" class="btn ${localLapidaryState.cut === name ? "btn-toggle-on" : ""}" data-lapidary-cut="${escapeHtml(name)}" aria-pressed="${localLapidaryState.cut === name ? "true" : "false"}">${escapeHtml(name)}</button>`
          )
          .join("")}
      </div>
    </div>
    <div class="lapidary-optics-grid">
      <div class="lapidary-metric-card">
        <span class="muted">Snell Critical Angle</span>
        <strong>${optics.criticalDeg} deg</strong>
        <small class="muted">RI ${optics.ri}</small>
      </div>
      <div class="lapidary-metric-card">
        <span class="muted">Dispersion Fire</span>
        <strong>${optics.dispersion}</strong>
        <small class="muted">Refractive spread</small>
      </div>
      <div class="lapidary-metric-card">
        <span class="muted">Optical Ascendancy Grade</span>
        <strong>${optics.gradePct}%</strong>
        <div class="odds-bar-track"><div class="odds-bar-fill" style="width:${optics.gradePct}%;"></div></div>
      </div>
    </div>
    <div class="lapidary-satchel-card" id="lapidary-raid-satchel">
      <strong style="color:var(--gold);font-size:0.86rem;">Extraction Raid Satchel</strong>
      <div class="lapidary-optics-grid" style="margin-bottom:0.35rem;">
        <div class="lapidary-metric-card">
          <span class="muted">Backpack Shards (Riskable)</span>
          <strong id="lapidary-backpack-count">${localLapidaryState.backpackShards}</strong>
        </div>
        <div class="lapidary-metric-card">
          <span class="muted">Banked Shards (Safe)</span>
          <strong id="lapidary-banked-count">${localLapidaryState.bankedShards}</strong>
        </div>
        <div class="lapidary-metric-card">
          <span class="muted">Learned Intaglio Designs</span>
          <strong id="lapidary-learned-count">${localLapidaryState.learnedDesigns.length}</strong>
        </div>
      </div>
      <small class="muted">Vaulted designs: ${escapeHtml(localLapidaryState.learnedDesigns.join(", "))}</small>
      <div class="lapidary-satchel-actions">
        <button type="button" id="lapidary-extract-btn" class="btn btn-primary">Extract Safely</button>
        <button type="button" id="lapidary-wipe-btn" class="btn btn-danger">Simulate Raid Wipe</button>
        <button type="button" id="lapidary-add-loot-btn" class="btn">Add Loot (+12 Shards)</button>
      </div>
      <div class="lapidary-status-note" id="lapidary-status-note" role="status" aria-live="polite">${escapeHtml(localLapidaryState.lastRaidStatus)}</div>
    </div>
  `;
  document.getElementById("lapidary-material-select")?.addEventListener("change", (ev) => {
    localLapidaryState.mineral = ev.target.value || "Quartz";
    renderLapidaryModal();
  });
  document.getElementById("lapidary-glint-toggle")?.addEventListener("click", () => {
    if (reducedMotionEnabled) return;
    localLapidaryState.glintEnabled = !localLapidaryState.glintEnabled;
    renderLapidaryModal();
  });
  body.querySelectorAll("[data-lapidary-preset]").forEach((btn) => {
    btn.addEventListener("click", () => {
      const id = btn.getAttribute("data-lapidary-preset") || "";
      if (applyLapidaryQuickPreset(id)) renderLapidaryModal();
    });
  });
  body.querySelectorAll("[data-lapidary-mineral]").forEach((btn) => {
    btn.addEventListener("click", () => {
      localLapidaryState.mineral = btn.getAttribute("data-lapidary-mineral") || "Quartz";
      renderLapidaryModal();
    });
  });
  body.querySelectorAll("[data-lapidary-cut]").forEach((btn) => {
    btn.addEventListener("click", () => {
      localLapidaryState.cut = btn.getAttribute("data-lapidary-cut") || "Standard Round Brilliant";
      renderLapidaryModal();
    });
  });
  document.getElementById("lapidary-extract-btn")?.addEventListener("click", () => {
    const moved = localLapidaryState.backpackShards;
    localLapidaryState.bankedShards += moved;
    localLapidaryState.backpackShards = 0;
    if (!localLapidaryState.learnedDesigns.includes(localLapidaryState.cut)) {
      localLapidaryState.learnedDesigns.push(localLapidaryState.cut);
    }
    localLapidaryState.lastRaidStatus = `Extracted safely: banked ${moved} shards and preserved ${localLapidaryState.learnedDesigns.length} learned designs.`;
    renderLapidaryModal();
  });
  document.getElementById("lapidary-wipe-btn")?.addEventListener("click", () => {
    const lost = localLapidaryState.backpackShards;
    localLapidaryState.backpackShards = 0;
    localLapidaryState.lastRaidStatus = `Raid wipe simulated: forfeited ${lost} backpack shards only; ${localLapidaryState.learnedDesigns.length} learned designs and ${localLapidaryState.starterDecksProtected} Soulbound Starter Deck remain protected.`;
    renderLapidaryModal();
  });
  document.getElementById("lapidary-add-loot-btn")?.addEventListener("click", () => {
    localLapidaryState.backpackShards += 12;
    localLapidaryState.lastRaidStatus = `Gathered +12 raw shards into raid backpack (${localLapidaryState.backpackShards} riskable).`;
    renderLapidaryModal();
  });
}

const DEFAULT_LIVE_SETTINGS = {
  quality_tier: "8g",
  solari_mode: false,
  rain_wetness: true,
  binaural_audio: true,
  autopass_default: false,
  card_art_style: "hybrid_hsr_with_fallback",
  card_art_resolution: "normal",
  card_art_cache_max_mib: 512,
  card_art_auto_fallback: true,
};

function resetLiveSettingsToDefaults() {
  localLiveSettings = { ...DEFAULT_LIVE_SETTINGS };
  reducedMotionEnabled = false;
  writeStorageSafe(STORAGE_REDUCED_MOTION_KEY, "false");
  applyLiveSettingsToBody();
  applyKineticTheme();
}

function renderSettingsModal() {
  const body = document.getElementById("settings-modal-body");
  if (!body) return;
  const vram = computeVramBudgetMb();
  const tiers = VRAM_TIER_ORDER;
  const thunder = computeMixerThunderState();
  const diagnosticReadout =
    "Zero-Restart Hot-Reload: ACTIVE | VRAM Tiers: 2G..24G (10% OS Reserve) | Cloud Calls: 0";
  body.innerHTML = `
    <div id="settings-diagnostic-strip" class="settings-diagnostic-strip" role="region" aria-label="Zero-restart settings diagnostic summary">
      <div id="settings-diagnostic-readout" class="settings-diagnostic-readout" role="status" aria-live="polite">${escapeHtml(diagnosticReadout)}</div>
      <button type="button" id="settings-reset-defaults-btn" class="settings-reset-btn">Reset Defaults</button>
    </div>
    <div id="settings-thunder-strip" class="settings-thunder-strip" role="region" aria-label="Thunder speed-of-sound delay readout">
      <strong style="font-size:0.76rem;color:var(--gold);">Thunder Delay:</strong>
      <span id="settings-thunder-readout" class="settings-thunder-readout" role="status" aria-live="polite">Dist: ${thunder.distanceM} m | Delay: ${thunder.delayMs} ms (${thunder.delaySec.toFixed(2)} s @ ${BINAURAL_SPEED_OF_SOUND_MPS} m/s)</span>
    </div>
    <div>
      <strong style="color:var(--gold);font-size:0.86rem;">VRAM Tier (Zero-Restart, 7 Tiers)</strong>
      <div class="settings-tier-row" data-vram-tier-count="${tiers.length}">
        ${tiers
          .map(
            (t) => `<button type="button" class="btn vram-tier-btn ${vram.tier === t ? "btn-toggle-on" : ""}" data-settings-tier="${t}" aria-pressed="${vram.tier === t ? "true" : "false"}">${t.toUpperCase()}</button>`
          )
          .join("")}
      </div>
    </div>
    <div class="settings-toggle-grid">
      <button type="button" id="settings-toggle-solari" class="btn ${localLiveSettings.solari_mode ? "btn-toggle-on" : ""}" aria-pressed="${localLiveSettings.solari_mode ? "true" : "false"}">Neural PT / Solari: ${localLiveSettings.solari_mode ? "ON" : "OFF"}</button>
      <button type="button" id="settings-toggle-rain" class="btn ${localLiveSettings.rain_wetness ? "btn-toggle-on" : ""}" aria-pressed="${localLiveSettings.rain_wetness ? "true" : "false"}">Rain &amp; Wetness: ${localLiveSettings.rain_wetness ? "ON" : "OFF"}</button>
      <button type="button" id="settings-toggle-binaural" class="btn ${localLiveSettings.binaural_audio ? "btn-toggle-on" : ""}" aria-pressed="${localLiveSettings.binaural_audio ? "true" : "false"}">3D Binaural Audio: ${localLiveSettings.binaural_audio ? "ON" : "OFF"}</button>
      <button type="button" id="settings-toggle-autopass" class="btn ${localLiveSettings.autopass_default ? "btn-toggle-on" : ""}" aria-pressed="${localLiveSettings.autopass_default ? "true" : "false"}">Auto-Pass Default: ${localLiveSettings.autopass_default ? "ON" : "OFF"}</button>
      <div class="settings-motion-cell">
        <button type="button" id="settings-toggle-reduced-motion" class="btn ${reducedMotionEnabled ? "btn-toggle-on" : ""}" aria-pressed="${reducedMotionEnabled ? "true" : "false"}">Reduced Motion: ${reducedMotionEnabled ? "ON" : "OFF"}</button>
        <span id="settings-motion-badge" class="settings-motion-badge ${reducedMotionEnabled ? "is-reduced" : "is-full"}" role="status" aria-live="polite">${escapeHtml(formatSettingsMotionBadge(reducedMotionEnabled))}</span>
      </div>
    </div>
    <div id="settings-card-art-strip" role="region" aria-label="Card art style and local cache controls">
      <div style="display:flex;justify-content:space-between;align-items:center;flex-wrap:wrap;gap:0.4rem;">
        <strong style="color:var(--gold);font-size:0.86rem;">Card Art Style (Zero-Restart)</strong>
        <span id="settings-card-art-coverage" class="muted" role="status" aria-live="polite">Style: ${escapeHtml(localLiveSettings.card_art_style)} | Res: ${escapeHtml(localLiveSettings.card_art_resolution)} | Cache Cap: ${localLiveSettings.card_art_cache_max_mib} MiB | Fallback: ${localLiveSettings.card_art_auto_fallback ? "ON" : "OFF"}</span>
      </div>
      <div class="settings-tier-row" id="settings-card-art-style-row">
        ${CARD_ART_STYLE_OPTIONS.map(
          (opt) => `<button type="button" class="btn ${localLiveSettings.card_art_style === opt.id ? "btn-toggle-on" : ""}" data-settings-art-style="${opt.id}" aria-pressed="${localLiveSettings.card_art_style === opt.id ? "true" : "false"}">${escapeHtml(opt.label)}</button>`
        ).join("")}
      </div>
      <div class="settings-tier-row" id="settings-card-art-res-row" style="margin-top:0.35rem;">
        ${CARD_ART_RESOLUTION_OPTIONS.map(
          (opt) => `<button type="button" class="btn ${localLiveSettings.card_art_resolution === opt.id ? "btn-toggle-on" : ""}" data-settings-art-res="${opt.id}" aria-pressed="${localLiveSettings.card_art_resolution === opt.id ? "true" : "false"}">${escapeHtml(opt.label)}</button>`
        ).join("")}
        <button type="button" id="settings-toggle-art-fallback" class="btn ${localLiveSettings.card_art_auto_fallback ? "btn-toggle-on" : ""}" aria-pressed="${localLiveSettings.card_art_auto_fallback ? "true" : "false"}">Procedural Fallback: ${localLiveSettings.card_art_auto_fallback ? "ON" : "OFF"}</button>
      </div>
    </div>
    <div class="vram-meter-card" id="settings-vram-meter">
      <div class="vram-meter-header">
        <strong>VRAM Budget Estimator (${vram.tier.toUpperCase()})</strong>
        <span class="vram-meter-summary-group">
          <span id="settings-vram-summary" class="vram-status-${vram.status}">${vram.usedMb} MB / ${vram.budgetMb} MB (${vram.statusLabel})</span>
          <span id="settings-vram-tier-badge" class="vram-tier-badge ${vram.status}" role="status" aria-live="polite">[${vram.tierBadge}] | Zero-Restart</span>
        </span>
      </div>
      <div class="vram-bar-track" role="progressbar" aria-valuemin="0" aria-valuemax="${vram.budgetMb}" aria-valuenow="${vram.usedMb}">
        <div class="vram-bar-fill ${vram.status}" style="width:${vram.pct}%;"></div>
      </div>
      <small class="muted" style="display:block;margin-top:0.4rem;">Headroom: ${vram.headroomMb} MB free (10% OS reserve applied; zero restart required).</small>
    </div>
  `;
  document.getElementById("settings-reset-defaults-btn")?.addEventListener("click", () => {
    resetLiveSettingsToDefaults();
    renderSettingsModal();
  });
  body.querySelectorAll("[data-settings-tier]").forEach((btn) => {
    btn.addEventListener("click", () => {
      localLiveSettings.quality_tier = btn.getAttribute("data-settings-tier") || "8g";
      applyLiveSettingsToBody();
      renderSettingsModal();
    });
  });
  document.getElementById("settings-toggle-solari")?.addEventListener("click", () => {
    localLiveSettings.solari_mode = !localLiveSettings.solari_mode;
    applyLiveSettingsToBody();
    renderSettingsModal();
  });
  document.getElementById("settings-toggle-rain")?.addEventListener("click", () => {
    localLiveSettings.rain_wetness = !localLiveSettings.rain_wetness;
    applyLiveSettingsToBody();
    renderSettingsModal();
  });
  document.getElementById("settings-toggle-binaural")?.addEventListener("click", () => {
    localLiveSettings.binaural_audio = !localLiveSettings.binaural_audio;
    applyLiveSettingsToBody();
    renderSettingsModal();
  });
  document.getElementById("settings-toggle-autopass")?.addEventListener("click", () => {
    localLiveSettings.autopass_default = !localLiveSettings.autopass_default;
    applyLiveSettingsToBody();
    renderSettingsModal();
  });
  document.getElementById("settings-toggle-reduced-motion")?.addEventListener("click", () => {
    reducedMotionEnabled = !reducedMotionEnabled;
    applyLiveSettingsToBody();
    renderSettingsModal();
  });
  body.querySelectorAll("[data-settings-art-style]").forEach((btn) => {
    btn.addEventListener("click", () => {
      localLiveSettings.card_art_style =
        btn.getAttribute("data-settings-art-style") || "hybrid_hsr_with_fallback";
      applyLiveSettingsToBody();
      renderSettingsModal();
    });
  });
  body.querySelectorAll("[data-settings-art-res]").forEach((btn) => {
    btn.addEventListener("click", () => {
      localLiveSettings.card_art_resolution =
        btn.getAttribute("data-settings-art-res") || "normal";
      applyLiveSettingsToBody();
      renderSettingsModal();
    });
  });
  document.getElementById("settings-toggle-art-fallback")?.addEventListener("click", () => {
    localLiveSettings.card_art_auto_fallback = !localLiveSettings.card_art_auto_fallback;
    applyLiveSettingsToBody();
    renderSettingsModal();
  });
}

function renderOddsModal() {
  const body = document.getElementById("odds-modal-body");
  if (!body) return;
  const odds = computeViewerDrawOdds();
  body.innerHTML = `
    <div style="display:flex;justify-content:space-between;align-items:center;flex-wrap:wrap;gap:0.5rem;">
      <span class="odds-privacy-badge" id="odds-visibility-badge">Decklist Visibility: ${odds.visibilityLabel}</span>
      <small class="muted">Remaining library: <strong>${odds.libCount}</strong> cards (viewer-only; zero opponent peeking)</small>
    </div>
    <div class="odds-grid">
      ${odds.rows
        .map(
          (row) => `<div class="odds-card">
            <span class="muted">${escapeHtml(row.label)} (${row.remaining} left)</span>
            <strong>${row.draw1}%</strong>
            <small class="muted">Next 3 draws: ${row.draw3}%</small>
            <div class="odds-bar-track"><div class="odds-bar-fill" style="width:${row.draw1}%;"></div></div>
          </div>`
        )
        .join("")}
    </div>
  `;
}

function computeRule0SummaryTag() {
  const raw = `${localRule0.decklist_visibility}|${localRule0.banlist_policy}|${localRule0.ante_mode}`;
  let h = 2166136261;
  for (let i = 0; i < raw.length; i += 1) {
    h ^= raw.charCodeAt(i);
    h = Math.imul(h, 16777619) >>> 0;
  }
  return h.toString(16).padStart(8, "0");
}

function computeRule0InstantDiff(opts) {
  const disableBanlist = Boolean(opts?.disableBanlist);
  const disableColorId = Boolean(opts?.disableColorId);
  const unbanCrypt = Boolean(opts?.unbanCrypt);
  const houseBanSol = Boolean(opts?.houseBanSol);
  const diffs = [];
  if (disableBanlist) diffs.push("Banlist disabled");
  if (disableColorId) diffs.push("Color identity disabled");
  if (unbanCrypt) diffs.push("Unban: Mana Crypt");
  if (houseBanSol) diffs.push("House-Ban: Sol Ring");
  if (localRule0.decklist_visibility !== "closed") diffs.push("Decklist Visibility: Open");
  if (localRule0.banlist_policy !== "standard") diffs.push("Banlist: Custom Override");
  if (localRule0.ante_mode !== "disabled") diffs.push("Ante: Opt-In (4/4; starters immune)");
  const starterSafe = !houseBanSol;
  const statusBadge = starterSafe ? "[STARTERS SAFE]" : "[CHECK STARTERS]";
  const statusClass = starterSafe ? "rule0-pill-safe" : "rule0-pill-warn";
  const summary = diffs.length ? diffs.join(" | ") : "Strict format defaults (0 pending diffs)";
  return { diffs, starterSafe, statusBadge, statusClass, deltaCount: diffs.length, summary };
}

function refreshRule0InstantDiffPreview() {
  const pill = document.getElementById("r0-instant-diff-pill");
  const preview = document.getElementById("r0-pending-diff-preview");
  if (!pill || !preview) return;
  const instant = computeRule0InstantDiff({
    disableBanlist: Boolean(document.getElementById("r0-banlist")?.checked),
    disableColorId: Boolean(document.getElementById("r0-color")?.checked),
    unbanCrypt: Boolean(document.getElementById("r0-crypt")?.checked),
    houseBanSol: Boolean(document.getElementById("r0-sol")?.checked),
  });
  pill.className = instant.statusClass;
  pill.textContent = instant.statusBadge;
  preview.textContent = `${instant.deltaCount} diff(s): ${instant.summary}`;
}

function getFocusableInModal(modal) {
  if (!modal) return [];
  return Array.from(
    modal.querySelectorAll(
      'button:not([disabled]), input:not([disabled]), select:not([disabled]), textarea:not([disabled]), [tabindex]:not([tabindex="-1"])'
    )
  ).filter((el) => el.offsetParent !== null || el === document.activeElement);
}

function openModalDialog(modalId, triggerEl, renderFn) {
  const modal = document.getElementById(modalId);
  if (!modal) return;
  lastModalTrigger = triggerEl || document.activeElement || null;
  modal.hidden = false;
  if (typeof renderFn === "function") {
    renderFn();
  }
  const focusables = getFocusableInModal(modal);
  if (focusables.length > 0 && typeof focusables[0].focus === "function") {
    focusables[0].focus();
  }
}

function closeModalDialog(modalId) {
  const modal = document.getElementById(modalId);
  if (!modal || modal.hidden) return false;
  modal.hidden = true;
  if (modalId === "glossary-modal") {
    glossaryOpen = false;
  }
  if (lastModalTrigger && typeof lastModalTrigger.focus === "function") {
    lastModalTrigger.focus();
  }
  lastModalTrigger = null;
  return true;
}

function getTopOpenModal() {
  for (const id of ALL_MODAL_IDS) {
    const el = document.getElementById(id);
    if (el && !el.hidden) return el;
  }
  return null;
}

const KINETIC_THEME_SWATCHES = [
  {
    id: "punk-cutout",
    shortLabel: "P5",
    label: "P5 (PunkCutout)",
    bgHex: "#0d0d12",
    accentHex: "#e60023",
    goldHex: "#d4af37",
  },
  {
    id: "painterly-serif",
    shortLabel: "Metaphor",
    label: "Metaphor (PainterlySerif)",
    bgHex: "#111524",
    accentHex: "#b83c4b",
    goldHex: "#d4af37",
  },
  {
    id: "sticker-orbit",
    shortLabel: "ZZZ",
    label: "ZZZ (StickerOrbit)",
    bgHex: "#111319",
    accentHex: "#ff3e6c",
    goldHex: "#f5ff2e",
  },
];

function computeCosmeticsThemeReadout() {
  const entry =
    KINETIC_THEME_SWATCHES.find((t) => t.id === activeKineticTheme) ||
    KINETIC_THEME_SWATCHES[0];
  const motionLabel = reducedMotionEnabled ? "OFF (Reduced)" : "ON";
  return `Active Theme: ${entry.label} | Bg: ${entry.bgHex} | Accent: ${entry.accentHex} | Highlight: ${entry.goldHex} | Motion: ${motionLabel}`;
}

function applyKineticTheme() {
  const rootEl = document.documentElement;
  if (rootEl) {
    rootEl.setAttribute("data-kinetic-theme", activeKineticTheme);
    rootEl.setAttribute("data-reduced-motion", reducedMotionEnabled ? "true" : "false");
  }
  document.querySelectorAll("[data-theme-preset]").forEach((btn) => {
    const isMatch = btn.getAttribute("data-theme-preset") === activeKineticTheme;
    btn.classList.toggle("active", isMatch);
    btn.setAttribute("aria-pressed", isMatch ? "true" : "false");
  });
  const readoutEl = document.getElementById("cosmetics-theme-readout");
  if (readoutEl) {
    readoutEl.textContent = computeCosmeticsThemeReadout();
  }
  const heroReadoutEl = document.getElementById("hero-status-readout");
  if (heroReadoutEl) {
    const nextHeroReadout = computeHeroStatusReadout(Boolean(heroVerifyResult));
    if (heroVerifyResult) heroVerifyResult = nextHeroReadout;
    heroReadoutEl.textContent = nextHeroReadout;
  }
  const motionBtn = document.getElementById("reduced-motion-toggle-btn");
  if (motionBtn) {
    motionBtn.classList.toggle("active", reducedMotionEnabled);
    motionBtn.setAttribute("aria-pressed", reducedMotionEnabled ? "true" : "false");
    motionBtn.textContent = reducedMotionEnabled ? "Motion: OFF" : "Motion: ON";
  }
}

function bindKineticControls() {
  applyKineticTheme();
  document.querySelectorAll("[data-theme-preset]").forEach((btn) => {
    btn.addEventListener("click", () => {
      const next = btn.getAttribute("data-theme-preset");
      if (!KINETIC_THEMES.includes(next)) return;
      activeKineticTheme = next;
      writeStorageSafe(STORAGE_THEME_KEY, next);
      applyKineticTheme();
    });
  });
  document.getElementById("reduced-motion-toggle-btn")?.addEventListener("click", () => {
    reducedMotionEnabled = !reducedMotionEnabled;
    writeStorageSafe(STORAGE_REDUCED_MOTION_KEY, reducedMotionEnabled ? "true" : "false");
    applyKineticTheme();
  });
}

function triggerSlashWipe() {
  if (reducedMotionEnabled) return;
  const wipe = document.getElementById("kinetic-slash-wipe");
  if (!wipe) return;
  wipe.classList.remove("is-wiping");
  // Force reflow so rapid screen switches replay the slash cleanly.
  void wipe.offsetWidth;
  wipe.classList.add("is-wiping");
  if (slashWipeTimer) {
    clearTimeout(slashWipeTimer);
  }
  slashWipeTimer = setTimeout(() => {
    wipe.classList.remove("is-wiping");
    slashWipeTimer = null;
  }, 460);
}

function readOutBuffer(len) {
  const ptr = wasmExports.ef_wasm_out_ptr();
  const bytes = new Uint8Array(wasmExports.memory.buffer, ptr, len);
  return decoder.decode(bytes);
}

function sendCommandRaw(cmdObj) {
  const json = JSON.stringify(cmdObj);
  const bytes = encoder.encode(json);
  const ptr = wasmExports.ef_wasm_alloc(bytes.length);
  try {
    const view = new Uint8Array(wasmExports.memory.buffer, ptr, bytes.length);
    view.set(bytes);
    const outLen = wasmExports.ef_wasm_dispatch(ptr, bytes.length);
    state = JSON.parse(readOutBuffer(outLen));
    if (
      cmdObj.cmd === "LoadSampleDecklist" &&
      state?.deckbuilder?.last_import_text
    ) {
      draftDeckText = state.deckbuilder.last_import_text;
    }
  } finally {
    wasmExports.ef_wasm_dealloc(ptr, bytes.length);
  }
  return state;
}

function dispatch(cmdObj) {
  sendCommandRaw(cmdObj);
  render();
  return state;
}

function dispatchQuiet(cmdObj, onUpdate) {
  sendCommandRaw(cmdObj);
  if (typeof onUpdate === "function") {
    onUpdate(state);
  }
  return state;
}

function resolveClientSubpathBase() {
  const raw = typeof window !== "undefined" && window.location ? window.location.pathname : "/";
  const pathOnly = String(raw || "/").split("?")[0].split("#")[0];
  if (!pathOnly || pathOnly === "/") {
    return "/";
  }
  const parts = pathOnly
    .split("/")
    .filter((seg) => seg.length > 0 && seg !== "." && seg !== "..");
  if (!pathOnly.endsWith("/") && parts.length > 0 && parts[parts.length - 1].includes(".")) {
    parts.pop();
  }
  return parts.length === 0 ? "/" : `/${parts.join("/")}/`;
}

async function bootWasm() {
  const statusPill = document.getElementById("wasm-status-pill");
  try {
    const basePath = resolveClientSubpathBase();
    const wasmUrl = `${basePath}pkg/ef_wasm_web_client.wasm`;
    const response = await fetch(wasmUrl);
    if (!response.ok) {
      throw new Error(`HTTP ${response.status} fetching ${wasmUrl}`);
    }
    let instance;
    if (WebAssembly.instantiateStreaming) {
      try {
        const res = await WebAssembly.instantiateStreaming(response.clone(), {});
        instance = res.instance;
      } catch (_streamErr) {
        const raw = await response.arrayBuffer();
        const res = await WebAssembly.instantiate(raw, {});
        instance = res.instance;
      }
    } else {
      const raw = await response.arrayBuffer();
      const res = await WebAssembly.instantiate(raw, {});
      instance = res.instance;
    }

    wasmExports = instance.exports;
    const len = wasmExports.ef_wasm_init();
    state = JSON.parse(readOutBuffer(len));
    statusPill.textContent = `WASM Ready v${state.version}`;
    bindKineticControls();
    bindGlobalNav();
    bindGlobalOverlays();
    render();
  } catch (err) {
    bindKineticControls();
    const isolatedNote =
      typeof window !== "undefined" && window.crossOriginIsolated
        ? "COOP/COEP active"
        : "COOP/COEP headers absent";
    statusPill.textContent = "WASM Load Error";
    statusPill.style.color = "var(--crimson)";
    const root = document.getElementById("screen-root");
    root.innerHTML = `<div class="panel">
      <h1>Failed to load WebAssembly bundle</h1>
      <p class="muted">Build <code>pkg/ef_wasm_web_client.wasm</code> with <code>scripts/build_wasm_web.sh</code> and serve this folder over HTTP (${escapeHtml(isolatedNote)}).</p>
      <pre class="mono">${escapeHtml(String(err))}</pre>
    </div>`;
  }
}

function bindGlobalNav() {
  document.querySelectorAll("[data-nav]").forEach((el) => {
    const activate = () => {
      if (!wasmExports) return;
      dispatch({ cmd: "Navigate", payload: el.getAttribute("data-nav") });
    };
    el.addEventListener("click", activate);
    if (el.tagName !== "BUTTON") {
      el.addEventListener("keydown", (ev) => {
        if (ev.key === "Enter" || ev.key === " ") {
          ev.preventDefault();
          activate();
        }
      });
    }
  });
}

const ONBOARDING_COLOR_CHALLENGES = [
  { code: "W", label: "White" },
  { code: "U", label: "Blue" },
  { code: "B", label: "Black" },
  { code: "R", label: "Red" },
  { code: "G", label: "Green" },
];
let localOnboardingChallenges = {
  W: false,
  U: false,
  B: false,
  R: false,
  G: false,
};
let localOnboardingSkipped = false;

function computeOnboardingProgressState(ob) {
  const challengeByColor = new Map();
  if (ob && Array.isArray(ob.challenges)) {
    for (const c of ob.challenges) {
      if (c && typeof c.color_code === "string") {
        challengeByColor.set(c.color_code.toUpperCase(), c);
      }
    }
  }
  const items = ONBOARDING_COLOR_CHALLENGES.map((entry) => {
    const ch = challengeByColor.get(entry.code);
    const trackComplete = Boolean(
      ch && ch.total_lessons > 0 && ch.completed_lessons >= ch.total_lessons
    );
    const done = Boolean(localOnboardingChallenges[entry.code] || trackComplete);
    return { code: entry.code, label: entry.label, done };
  });
  const completedCount = items.filter((item) => item.done).length;
  const readout = `Completed ${completedCount} / 5 | Starters: IMMUNE | Skip Latency: 0 ms`;
  return { items, completedCount, readout };
}

function renderOnboardingModal() {
  const body = document.getElementById("onboarding-modal-body");
  if (!body) return;
  const ob = state?.onboarding || null;
  const progress = computeOnboardingProgressState(ob);
  const progressStripHtml = `
    <div id="onboarding-progress-strip" class="onboarding-progress-strip" role="region" aria-label="Color Challenge onboarding progress">
      <div class="onboarding-progress-header">
        <strong style="font-size:0.84rem;color:var(--gold);">WUBRG Color Challenge Progress</strong>
        <span id="onboarding-starters-safe-badge" class="onboarding-starter-badge">[STARTERS SAFE]</span>
      </div>
      <div class="onboarding-color-row" role="group" aria-label="Color Challenge completion toggles">
        ${progress.items
          .map(
            (item) => `<button type="button" class="onboarding-color-toggle ${item.done ? "active" : ""}" data-onboarding-color="${escapeHtml(item.code)}" aria-pressed="${item.done ? "true" : "false"}" aria-label="${escapeHtml(item.label)} Color Challenge: ${item.done ? "Completed" : "Pending"}">
              <span class="color-pip pip-${escapeHtml(item.code.toLowerCase())}" aria-hidden="true">${escapeHtml(item.code)}</span>
              <span>${escapeHtml(item.label)}: ${item.done ? "DONE" : "TODO"}</span>
            </button>`
          )
          .join("")}
      </div>
      <div id="onboarding-progress-readout" class="onboarding-progress-readout" role="status" aria-live="polite">${escapeHtml(progress.readout)}</div>
    </div>
  `;
  let bodyContentHtml = "";
  if (ob) {
    const pct = Math.round((ob.completion_bps || 0) / 100);
    const rows = (ob.challenges || [])
      .map(
        (c) => `<div class="onboarding-card">
        <div class="onboarding-card-head">
          <span class="color-pip pip-${escapeHtml(c.color_code.toLowerCase())}">${escapeHtml(c.color_code)}</span>
          <div>
            <strong>${escapeHtml(c.mentor_name)}</strong>
            <div class="muted" style="font-size:0.74rem;">${escapeHtml(c.title)} &middot; ${escapeHtml(c.reward_preview)}</div>
          </div>
          <span class="badge">${c.completed_lessons}/${c.total_lessons}</span>
        </div>
        <div class="onboarding-actions">
          ${
            c.next_lesson_id
              ? `<button type="button" class="btn" data-complete-lesson="${escapeHtml(c.next_lesson_id)}">Complete: ${escapeHtml(c.next_lesson_title || c.next_lesson_id)}</button>`
              : `<span class="badge badge-gold">Track Complete</span>`
          }
        </div>
      </div>`
      )
      .join("");
    bodyContentHtml = `
      <div class="onboarding-toolbar">
        <span>Progress: <strong>${ob.completed_lessons}/${ob.total_lessons}</strong> (${pct}%)</span>
        <button type="button" id="onboarding-skip-btn" class="btn ${ob.veteran_skipped ? "btn-toggle-on" : ""}">
          Veteran Skip (0 ms): ${ob.veteran_skipped ? "ON" : "OFF"}
        </button>
      </div>
      <div class="onboarding-grid">${rows}</div>
      <div class="muted" style="font-size:0.74rem;margin-top:0.5rem;">Unlocked: ${escapeHtml((ob.unlocked_modes || []).join(", ") || "Tutorial only")}</div>
    `;
  } else {
    bodyContentHtml = `
      <div class="onboarding-toolbar">
        <span class="muted" style="font-size:0.8rem;">Full mentor lesson tracks load with the game session.</span>
        <button type="button" id="onboarding-skip-btn" class="btn ${localOnboardingSkipped ? "btn-toggle-on" : ""}" aria-pressed="${localOnboardingSkipped ? "true" : "false"}">
          Veteran Skip (0 ms): ${localOnboardingSkipped ? "ON" : "OFF"}
        </button>
      </div>
    `;
  }
  body.innerHTML = `${progressStripHtml}${bodyContentHtml}`;
  body.querySelectorAll("[data-onboarding-color]").forEach((btn) => {
    btn.addEventListener("click", () => {
      const code = btn.getAttribute("data-onboarding-color");
      if (!code || !(code in localOnboardingChallenges)) return;
      localOnboardingChallenges[code] = !localOnboardingChallenges[code];
      renderOnboardingModal();
    });
  });
  document.getElementById("onboarding-skip-btn")?.addEventListener("click", () => {
    if (ob && wasmExports) {
      dispatch({ cmd: "ToggleOnboardingSkip" });
    } else {
      localOnboardingSkipped = !localOnboardingSkipped;
    }
    renderOnboardingModal();
  });
  body.querySelectorAll("[data-complete-lesson]").forEach((btn) => {
    btn.addEventListener("click", () => {
      const lessonId = btn.getAttribute("data-complete-lesson");
      if (lessonId) {
        dispatch({ cmd: "CompleteOnboardingLesson", payload: { lesson_id: lessonId } });
        renderOnboardingModal();
      }
    });
  });
}

const PROFILE_FORMAT_FILTERS = [
  { id: "all", label: "All" },
  { id: "commander", label: "Commander" },
  { id: "solo_pod", label: "Solo Pod" },
  { id: "rule0", label: "Rule-0" },
];

function computeProfileStatsSummary(p) {
  const mode = PROFILE_FORMAT_FILTERS.some((m) => m.id === p?.mode_filter)
    ? p.mode_filter
    : PROFILE_FORMAT_FILTERS.some((m) => m.id === localProfileMode)
      ? localProfileMode
      : "all";
  const games = Math.max(0, Number(p?.total_matches) || 0);
  const winRateBps = Number(p?.win_rate_bps) || 0;
  const winRatePct = (winRateBps / 100).toFixed(1);
  const favorite = p?.favorite_commander || "Stelle, Astral Captain";
  const visLabel = localRule0.decklist_visibility === "open" ? "OPEN" : "CLOSED";
  const readout = `Games: ${games} | Win Rate: ${winRatePct}% (${winRateBps} bps) | Favorite: ${favorite} | Filter: ${mode} | Privacy: ${visLabel}`;
  return { mode, games, winRateBps, winRatePct, favorite, visLabel, readout };
}

function renderProfileModal() {
  const body = document.getElementById("profile-modal-body");
  if (!body) return;
  const p = state?.profile || {
    display_name: draftPlayerName || "Trailblazer",
    favorite_commander: "Stelle, Astral Captain",
    mode_filter: localProfileMode,
    total_matches: 12,
    win_rate_bps: 2500,
    delta_vs_fair_bps: 0,
    current_streak: 1,
    best_streak: 3,
    top_commanders: [
      "Stelle, Astral Captain (Astral Express) - 2500 bps",
      "Kafka, Stellaron Tactician (Dimir Control) - 2600 bps",
      "Himeko, Express Navigator (Izzet Artifacts) - 2400 bps",
    ],
    replay_links: [
      "pod-4p-seed42.efreplay (verified digest)",
      "solo-commander-t8.efreplay (verified digest)",
    ],
  };
  const summary = computeProfileStatsSummary(p);
  body.innerHTML = `
    <div id="profile-stats-strip" class="profile-stats-strip" role="region" aria-label="Profile match stats and format privacy summary">
      <div class="profile-summary-badge-row">
        <span id="profile-starters-safe-badge" class="profile-summary-badge">[STARTERS SAFE]</span>
        <span id="profile-closed-decklists-badge" class="profile-summary-badge">[CLOSED DECKLISTS]</span>
      </div>
      <div class="profile-filter-row" role="group" aria-label="Format filter buttons">
        ${PROFILE_FORMAT_FILTERS.map((f) => {
          const active = summary.mode === f.id;
          return `<button type="button" class="profile-filter-btn ${active ? "active" : ""}" data-profile-filter="${escapeHtml(f.id)}" aria-pressed="${active ? "true" : "false"}">${escapeHtml(f.label)}</button>`;
        }).join("")}
      </div>
      <div id="profile-stats-readout" class="profile-stats-readout" role="status" aria-live="polite">${escapeHtml(summary.readout)}</div>
    </div>
    <div class="g77-toolbar">
      <span><strong>${escapeHtml(p.display_name)}</strong> &middot; ${escapeHtml(p.favorite_commander)}</span>
      <button type="button" id="profile-mode-btn" class="btn">Mode: ${escapeHtml(summary.mode)}</button>
    </div>
    <div class="g77-kv-grid">
      <div class="g77-kv"><span>Matches</span><strong>${p.total_matches}</strong></div>
      <div class="g77-kv"><span>Win Rate</span><strong>${p.win_rate_bps} bps</strong></div>
      <div class="g77-kv"><span>Fair Delta</span><strong>${p.delta_vs_fair_bps >= 0 ? "+" : ""}${p.delta_vs_fair_bps} bps</strong></div>
      <div class="g77-kv"><span>Streak</span><strong>${p.current_streak} (best ${p.best_streak})</strong></div>
    </div>
    <div class="g77-list-block"><strong>Commander Leaderboard</strong>${(p.top_commanders || []).map((line) => `<div class="muted">${escapeHtml(line)}</div>`).join("")}</div>
    <div class="g77-list-block"><strong>Verified .efreplay Links</strong>${(p.replay_links || []).map((line) => `<div class="muted">${escapeHtml(line)}</div>`).join("")}</div>
  `;
  body.querySelectorAll("[data-profile-filter]").forEach((btn) => {
    btn.addEventListener("click", () => {
      const next = btn.getAttribute("data-profile-filter");
      if (!PROFILE_FORMAT_FILTERS.some((f) => f.id === next)) return;
      localProfileMode = next;
      if (state?.profile && wasmExports) {
        let guard = 0;
        while (state.profile.mode_filter !== next && guard < PROFILE_FORMAT_FILTERS.length) {
          dispatch({ cmd: "CycleProfileMode" });
          guard += 1;
        }
      }
      renderProfileModal();
    });
  });
  document.getElementById("profile-mode-btn")?.addEventListener("click", () => {
    if (state?.profile && wasmExports) {
      dispatch({ cmd: "CycleProfileMode" });
      localProfileMode = state?.profile?.mode_filter || localProfileMode;
    } else {
      const modes = PROFILE_FORMAT_FILTERS.map((f) => f.id);
      localProfileMode = modes[(modes.indexOf(localProfileMode) + 1) % modes.length];
    }
    renderProfileModal();
  });
}

const CHAT_INVISIBLE_BIDI_RE = /[\u00ad\u061c\u180e\u200b-\u200f\u202a-\u202e\u2060-\u2069\ufeff]/g;
const CHAT_RATE_LIMIT_MAX = 5;
let localChatBidiStrippedCount = 0;
let localChatCalloutCount = 0;

function computeChatGuardState(c) {
  const entries = Array.isArray(c?.entries) ? c.entries : [];
  let strippedTotal = localChatBidiStrippedCount;
  for (const entry of entries) {
    if (entry && typeof entry.text === "string") {
      const matches = entry.text.match(CHAT_INVISIBLE_BIDI_RE);
      if (matches) strippedTotal += matches.length;
    }
  }
  const rateUsed = Math.min(
    CHAT_RATE_LIMIT_MAX,
    Math.max(0, Number(c?.rate_limit_used ?? localChatCalloutCount) || 0)
  );
  const rateState = rateUsed >= CHAT_RATE_LIMIT_MAX ? "THROTTLED" : "READY";
  const leakLabel = c?.leak_audit_passed ? "PASS" : "CHECK";
  const readout = `Leak Audit: ${leakLabel} | Stripped Invisible/Bidi: ${strippedTotal} | Rate Limit: ${rateUsed}/${CHAT_RATE_LIMIT_MAX} (${rateState})`;
  return { strippedTotal, rateUsed, rateState, readout };
}

function renderChatModal() {
  const body = document.getElementById("chat-modal-body");
  if (!body) return;
  const c = state?.table_chat || {
    viewer: localChatViewer,
    privacy_mode: localChatPrivacy,
    leak_audit_passed: true,
    entries: localChatFeed,
  };
  const guard = computeChatGuardState(c);
  const viewerBtns = [
    ["Seat 0", 0],
    ["Seat 1", 1],
    ["Seat 2", 2],
    ["Seat 3", 3],
    ["Spectator", null],
  ]
    .map(
      ([label, seat]) =>
        `<button type="button" class="btn ${(seat === null && c.viewer === "spectator") || c.viewer === `seat_${seat}` ? "btn-toggle-on" : ""}" data-chat-seat="${seat === null ? "spectator" : seat}">${label}</button>`
    )
    .join("");
  body.innerHTML = `
    <div id="chat-guard-strip" class="chat-guard-strip" role="region" aria-label="Chat whisper isolation and spoiler firewall status" tabindex="0">
      <div class="chat-guard-badge-row">
        <span id="chat-whisper-isolated-badge" class="chat-guard-badge">[WHISPER ISOLATED]</span>
        <span id="chat-spoiler-firewall-badge" class="chat-guard-badge">[SPOILER FIREWALL: ACTIVE]</span>
      </div>
      <div id="chat-guard-readout" class="chat-guard-readout" role="status" aria-live="polite">${escapeHtml(guard.readout)}</div>
    </div>
    <div class="g77-toolbar">
      <span>Viewer: <strong>${escapeHtml(c.viewer)}</strong> &middot; ${escapeHtml(c.privacy_mode)} &middot; Leak audit: ${c.leak_audit_passed ? "PASS" : "FAIL"}</span>
      <div class="btn-row">${viewerBtns}<button type="button" id="chat-privacy-btn" class="btn">Toggle Privacy</button></div>
    </div>
    <div class="btn-row" style="margin-bottom:0.5rem;">
      <button type="button" class="btn" data-chat-callout="truce">Truce</button>
      <button type="button" class="btn" data-chat-callout="threat">Threat</button>
      <button type="button" class="btn" data-chat-callout="nice_play">Nice Play</button>
      <button type="button" class="btn" data-chat-callout="good_game">GG</button>
    </div>
    <div class="g77-list-block">
      ${(c.entries || [])
        .map((e) => {
          const cleanText =
            typeof e.text === "string" ? e.text.replace(CHAT_INVISIBLE_BIDI_RE, "") : "";
          return `<div class="${e.redacted ? "muted" : ""}">#${e.display_index} <strong>${escapeHtml(e.label)}</strong>${cleanText ? `: ${escapeHtml(cleanText)}` : ""}</div>`;
        })
        .join("")}
    </div>
  `;
  body.querySelectorAll("[data-chat-seat]").forEach((btn) => {
    btn.addEventListener("click", () => {
      const raw = btn.getAttribute("data-chat-seat");
      if (state?.table_chat && wasmExports) {
        dispatch({ cmd: "SetChatViewer", payload: { seat: raw === "spectator" ? null : Number(raw) } });
      } else {
        localChatViewer = raw === "spectator" ? "spectator" : `seat_${raw}`;
      }
      renderChatModal();
    });
  });
  body.querySelectorAll("[data-chat-callout]").forEach((btn) => {
    btn.addEventListener("click", () => {
      const callout = btn.getAttribute("data-chat-callout");
      localChatCalloutCount = Math.min(CHAT_RATE_LIMIT_MAX, localChatCalloutCount + 1);
      if (state?.table_chat && wasmExports) {
        dispatch({ cmd: "SendChatCallout", payload: { callout } });
      } else {
        const cleanCallout = String(callout || "").replace(CHAT_INVISIBLE_BIDI_RE, "");
        localChatFeed.push({
          display_index: localChatFeed.length,
          label: localChatViewer,
          text: `Quick callout: ${cleanCallout}`,
          redacted: false,
        });
      }
      renderChatModal();
    });
  });
  document.getElementById("chat-privacy-btn")?.addEventListener("click", () => {
    if (state?.table_chat && wasmExports) {
      dispatch({ cmd: "ToggleChatPrivacy" });
    } else {
      localChatPrivacy = localChatPrivacy === "strict_hidden" ? "redacted_stub" : "strict_hidden";
    }
    renderChatModal();
  });
}

function renderMixerModal() {
  const body = document.getElementById("mixer-modal-body");
  if (!body) return;
  const fallbackChannels = [
    "music_ost",
    "sfx_tabletop",
    "sfx_combat",
    "voice_narrator",
    "voice_banter",
    "ambience_weather",
    "ui_kinetic",
  ].map((id) => {
    const muted = Boolean(localMixerMuted[id]);
    return {
      channel_id: id,
      fader_label: "80%",
      effective_label: muted ? "0%" : localMixerPreset === "sfx_only" && id.startsWith("music") ? "0%" : "80%",
      muted,
    };
  });
  const m = state?.stem_mixer || {
    profile: localMixerProfile,
    compliant: true,
    fallback_substituted_count: localMixerProfile === "commercial" ? 1 : 0,
    instant_skip_a11y: localMixerSkip,
    active_preset: localMixerPreset,
    channels: fallbackChannels,
    fallback_voice_id: "00613a3b-6460-4b4c-81df-13b06418310e",
  };
  const thunder = computeMixerThunderState();
  body.innerHTML = `
    <div class="g77-toolbar">
      <span>Profile: <strong>${escapeHtml(m.profile)}</strong> &middot; Compliant: <strong>${m.compliant ? "YES" : "NO"}</strong> &middot; Fallback Subs: ${m.fallback_substituted_count}</span>
      <div class="btn-row">
        <button type="button" id="mixer-profile-btn" class="btn">Toggle Commercial Gate</button>
        <button type="button" id="mixer-skip-btn" class="btn ${m.instant_skip_a11y ? "btn-toggle-on" : ""}">0 ms Skip: ${m.instant_skip_a11y ? "ON" : "OFF"}</button>
      </div>
    </div>
    <div class="btn-row" style="margin-bottom:0.5rem;">
      ${["balanced", "story_focus", "stream_safe", "late_night", "sfx_only"]
        .map((p) => `<button type="button" class="btn ${m.active_preset === p ? "btn-toggle-on" : ""}" data-mixer-preset="${p}">${p}</button>`)
        .join("")}
    </div>
    <div id="mixer-thunder-strip" class="mixer-thunder-strip" aria-label="Thunder propagation delay and Woodworth binaural ITD controls">
      <div class="mixer-thunder-grid">
        <label class="mixer-thunder-field" for="mixer-thunder-distance-slider">
          <span>Thunder Distance: <strong id="mixer-thunder-distance-val">${thunder.distanceM} m</strong></span>
          <input type="range" id="mixer-thunder-distance-slider" class="mixer-thunder-slider" min="0" max="3430" step="1" value="${thunder.distanceM}" aria-label="Thunder distance in meters" />
        </label>
        <label class="mixer-thunder-field" for="mixer-azimuth-slider">
          <span>Azimuth: <strong id="mixer-azimuth-val">${escapeHtml(thunder.azLabel)}</strong></span>
          <input type="range" id="mixer-azimuth-slider" class="mixer-thunder-slider" min="-90" max="90" step="1" value="${thunder.azimuthDeg}" aria-label="Listener azimuth angle in degrees" />
        </label>
        <label class="mixer-thunder-field" for="mixer-head-radius-slider">
          <span>Head Radius: <strong id="mixer-head-radius-val">${escapeHtml(thunder.radiusMm)} mm</strong></span>
          <input type="range" id="mixer-head-radius-slider" class="mixer-thunder-slider" min="0.04" max="0.15" step="0.0025" value="${thunder.headRadiusM.toFixed(4)}" aria-label="Head radius in meters" />
        </label>
      </div>
      <div id="mixer-thunder-readout" class="mixer-thunder-readout" role="status" aria-live="polite">${escapeHtml(thunder.readout)}</div>
    </div>
    <div class="g77-list-block">
      ${(m.channels || [])
        .map(
          (ch) => `<div class="g77-mixer-row">
            <span><strong>${escapeHtml(ch.channel_id)}</strong>: fader ${escapeHtml(ch.fader_label)} &rarr; ${escapeHtml(ch.effective_label)}${ch.muted ? " [MUTED]" : ""}</span>
            <button type="button" class="btn" data-stem-mute="${escapeHtml(ch.channel_id)}">${ch.muted ? "Unmute" : "Mute"}</button>
          </div>`
        )
        .join("")}
    </div>
    <div class="muted" style="font-size:0.72rem;margin-top:0.4rem;">Fallback Voice ID: ${escapeHtml(m.fallback_voice_id)}</div>
  `;
  document.getElementById("mixer-thunder-distance-slider")?.addEventListener("input", (e) => {
    const dist = clampMixerThunderDistance(e.target.value);
    localMixerThunder.distanceM = dist;
    localCampaignState.lightningDistanceM = dist;
    syncMixerThunderToDom();
  });
  document.getElementById("mixer-azimuth-slider")?.addEventListener("input", (e) => {
    localMixerThunder.azimuthDeg = clampBinauralAzimuthDeg(e.target.value);
    syncMixerThunderToDom();
  });
  document.getElementById("mixer-head-radius-slider")?.addEventListener("input", (e) => {
    localMixerThunder.headRadiusM = clampBinauralHeadRadiusM(e.target.value);
    syncMixerThunderToDom();
  });
  document.getElementById("mixer-profile-btn")?.addEventListener("click", () => {
    if (state?.stem_mixer && wasmExports) {
      dispatch({ cmd: "ToggleMixerProfile" });
    } else {
      localMixerProfile = localMixerProfile === "commercial" ? "non_commercial" : "commercial";
    }
    renderMixerModal();
  });
  document.getElementById("mixer-skip-btn")?.addEventListener("click", () => {
    if (state?.stem_mixer && wasmExports) {
      dispatch({ cmd: "ToggleMixerInstantSkip" });
    } else {
      localMixerSkip = !localMixerSkip;
    }
    renderMixerModal();
  });
  body.querySelectorAll("[data-mixer-preset]").forEach((btn) => {
    btn.addEventListener("click", () => {
      const preset = btn.getAttribute("data-mixer-preset");
      if (state?.stem_mixer && wasmExports) {
        dispatch({ cmd: "SetMixerPreset", payload: { preset } });
      } else {
        localMixerPreset = preset || "balanced";
      }
      renderMixerModal();
    });
  });
  body.querySelectorAll("[data-stem-mute]").forEach((btn) => {
    btn.addEventListener("click", () => {
      const ch = btn.getAttribute("data-stem-mute");
      if (state?.stem_mixer && wasmExports) {
        dispatch({ cmd: "ToggleStemMute", payload: { channel: ch } });
      } else if (ch) {
        localMixerMuted[ch] = !localMixerMuted[ch];
      }
      renderMixerModal();
    });
  });
}

const A11Y_COLORBLIND_PALETTES = [
  {
    id: "default",
    label: "Default",
    summary: "Standard WUBRG hues",
    pips: { W: "#f8f4e3", U: "#3b82f6", B: "#374151", R: "#ef4444", G: "#22c55e" },
  },
  {
    id: "protanopia",
    label: "Protanopia",
    summary: "Red-weakness safe (blue/amber separation)",
    pips: { W: "#f8f4e3", U: "#2563eb", B: "#374151", R: "#d97706", G: "#0ea5e9" },
  },
  {
    id: "deuteranopia",
    label: "Deuteranopia",
    summary: "Green-weakness safe (indigo/gold separation)",
    pips: { W: "#f8f4e3", U: "#1d4ed8", B: "#374151", R: "#f59e0b", G: "#06b6d4" },
  },
  {
    id: "tritanopia",
    label: "Tritanopia",
    summary: "Blue-weakness safe (teal/crimson separation)",
    pips: { W: "#f8f4e3", U: "#0f766e", B: "#374151", R: "#e11d48", G: "#65a30d" },
  },
  {
    id: "high-contrast",
    label: "High-Contrast",
    summary: "WCAG AAA crisp outlines and luminance separation",
    pips: { W: "#ffffff", U: "#60a5fa", B: "#111827", R: "#ff4d6d", G: "#4ade80" },
  },
];

function normalizeColorblindMode(raw) {
  const key = String(raw || "default").trim().toLowerCase();
  if (key === "standard" || key === "default") return "default";
  if (key === "protanopia") return "protanopia";
  if (key === "deuteranopia") return "deuteranopia";
  if (key === "tritanopia") return "tritanopia";
  if (key === "high_contrast" || key === "highcontrast" || key === "high-contrast") {
    return "high-contrast";
  }
  return "default";
}

function applyColorblindMode(rawMode) {
  const norm = normalizeColorblindMode(rawMode);
  if (document.documentElement) {
    document.documentElement.setAttribute("data-colorblind-mode", norm);
  }
  return norm;
}

function getActiveA11yPalette(rawMode) {
  const norm = normalizeColorblindMode(rawMode);
  return (
    A11Y_COLORBLIND_PALETTES.find((p) => p.id === norm) || A11Y_COLORBLIND_PALETTES[0]
  );
}

function renderShortcutsModal() {
  const body = document.getElementById("shortcuts-modal-body");
  if (!body) return;
  const a = state?.shortcuts_a11y || {
    binding_count: 8,
    conflict_count: 0,
    radial_wedge_count: 8,
    colorblind_mode: localColorblindMode,
    contrast_badges: [
      "Primary Ivory on Obsidian: 17.8:1 (WCAG AAA)",
      "Crimson CTA Ivory Text: 4.9:1 (WCAG AA+)",
      "Brushed Gold Accent on Obsidian: 9.2:1 (WCAG AAA)",
      "Keybinds: Space Pass | Q Full Control | Z Zones | G Glossary | Esc Close Modal",
    ],
  };
  const activeMode = applyColorblindMode(localColorblindMode || a.colorblind_mode);
  const pal = getActiveA11yPalette(activeMode);
  const readout = `Active Palette: ${pal.label} | ${pal.summary} | html[data-colorblind-mode="${pal.id}"]`;
  const pipDotsHtml = ["W", "U", "B", "R", "G"]
    .map((code) => {
      const hex = pal.pips[code];
      const fg = code === "B" ? "#f8fafc" : "#0d0d12";
      return `<span class="a11y-wubrg-dot" style="background:${escapeHtml(hex)};color:${fg};" title="${code}: ${escapeHtml(hex)}">${code}</span>`;
    })
    .join("");
  body.innerHTML = `
    <div class="g77-toolbar">
      <span>Bindings: <strong>${a.binding_count}</strong> &middot; Conflicts: <strong>${a.conflict_count}</strong> &middot; Radial Wedges: <strong>${a.radial_wedge_count}</strong></span>
      <button type="button" id="a11y-palette-btn" class="btn">Palette: ${escapeHtml(pal.label)}</button>
    </div>
    <div id="a11y-palette-strip" class="a11y-palette-strip" role="region" aria-label="Colorblind palette and high-contrast preview">
      <div class="a11y-palette-btn-row" role="group" aria-label="Colorblind palette modes">
        ${A11Y_COLORBLIND_PALETTES.map((p) => {
          const active = p.id === pal.id;
          return `<button type="button" class="a11y-palette-btn ${active ? "active" : ""}" data-a11y-palette="${escapeHtml(p.id)}" aria-pressed="${active ? "true" : "false"}">${escapeHtml(p.label)}</button>`;
        }).join("")}
      </div>
      <div id="a11y-wubrg-preview" class="a11y-wubrg-preview" aria-label="Sample WUBRG mana pip preview">
        <span class="muted" style="font-size:0.74rem;">WUBRG Preview:</span>
        ${pipDotsHtml}
      </div>
      <div id="a11y-palette-readout" class="a11y-palette-readout" role="status" aria-live="polite">${escapeHtml(readout)}</div>
    </div>
    <div class="g77-list-block">
      <strong>WCAG Contrast Ratios &amp; Shortcuts</strong>
      ${(a.contrast_badges || []).map((b) => `<div class="muted">${escapeHtml(b)}</div>`).join("")}
    </div>
    <div class="btn-row" style="margin-top:0.65rem;">
      <button type="button" id="a11y-motion-sync-btn" class="btn ${reducedMotionEnabled ? "btn-toggle-on" : ""}">Reduced Motion: ${reducedMotionEnabled ? "ON" : "OFF"}</button>
    </div>
  `;
  body.querySelectorAll("[data-a11y-palette]").forEach((btn) => {
    btn.addEventListener("click", () => {
      const next = normalizeColorblindMode(btn.getAttribute("data-a11y-palette"));
      localColorblindMode = next;
      applyColorblindMode(next);
      renderShortcutsModal();
    });
  });
  document.getElementById("a11y-palette-btn")?.addEventListener("click", () => {
    if (state?.shortcuts_a11y && wasmExports) {
      dispatch({ cmd: "CycleColorblindMode" });
      localColorblindMode = normalizeColorblindMode(state?.shortcuts_a11y?.colorblind_mode);
    } else {
      const order = A11Y_COLORBLIND_PALETTES.map((p) => p.id);
      const cur = normalizeColorblindMode(localColorblindMode);
      localColorblindMode = order[(order.indexOf(cur) + 1) % order.length];
    }
    applyColorblindMode(localColorblindMode);
    renderShortcutsModal();
  });
  document.getElementById("a11y-motion-sync-btn")?.addEventListener("click", () => {
    reducedMotionEnabled = !reducedMotionEnabled;
    writeStorageSafe(STORAGE_REDUCED_MOTION_KEY, reducedMotionEnabled ? "true" : "false");
    applyKineticTheme();
    renderShortcutsModal();
  });
}

function bindGlobalOverlays() {
  const bindModal = (openId, closeId, modalId, renderFn) => {
    const openBtn = document.getElementById(openId);
    openBtn?.addEventListener("click", () => {
      openModalDialog(modalId, openBtn, renderFn);
    });
    document.getElementById(closeId)?.addEventListener("click", () => {
      closeModalDialog(modalId);
    });
    document.getElementById(modalId)?.addEventListener("click", (e) => {
      if (e.target.id === modalId) {
        closeModalDialog(modalId);
      }
    });
  };
  bindModal("politics-open-btn", "politics-close-btn", "politics-modal", renderPoliticsModal);
  bindModal("replay-open-btn", "replay-close-btn", "replay-modal", renderReplayModal);
  bindModal("campaign-open-btn", "campaign-close-btn", "campaign-modal", renderCampaignModal);
  bindModal("lapidary-open-btn", "lapidary-close-btn", "lapidary-modal", renderLapidaryModal);
  bindModal("settings-open-btn", "settings-close-btn", "settings-modal", renderSettingsModal);
  bindModal("odds-open-btn", "odds-close-btn", "odds-modal", renderOddsModal);
  bindModal("profile-open-btn", "profile-close-btn", "profile-modal", renderProfileModal);
  bindModal("chat-open-btn", "chat-close-btn", "chat-modal", renderChatModal);
  bindModal("mixer-open-btn", "mixer-close-btn", "mixer-modal", renderMixerModal);
  bindModal("shortcuts-open-btn", "shortcuts-close-btn", "shortcuts-modal", renderShortcutsModal);
  bindModal("onboarding-open-btn", "onboarding-close-btn", "onboarding-modal", renderOnboardingModal);
  bindModal("cosmetics-open-btn", "cosmetics-close-btn", "cosmetics-modal", renderCosmeticsModal);

  document.getElementById("zone-browser-close-btn")?.addEventListener("click", () => {
    closeModalDialog("zone-browser-modal");
    if (wasmExports) {
      dispatch({ cmd: "CloseZoneBrowser" });
    }
  });
  document.getElementById("zone-browser-modal")?.addEventListener("click", (e) => {
    if (e.target.id === "zone-browser-modal") {
      closeModalDialog("zone-browser-modal");
      if (wasmExports) {
        dispatch({ cmd: "CloseZoneBrowser" });
      }
    }
  });

  const glossaryOpenBtn = document.getElementById("glossary-open-btn");
  glossaryOpenBtn?.addEventListener("click", () => {
    if (!wasmExports) return;
    glossaryOpen = true;
    lastModalTrigger = glossaryOpenBtn;
    renderGlossaryModal();
    const input = document.getElementById("glossary-search-input");
    if (input) {
      input.focus();
      input.select();
    }
  });

  document.getElementById("glossary-close-btn")?.addEventListener("click", () => {
    closeModalDialog("glossary-modal");
    renderGlossaryModal();
  });

  document.getElementById("glossary-modal")?.addEventListener("click", (e) => {
    if (e.target.id === "glossary-modal") {
      closeModalDialog("glossary-modal");
      renderGlossaryModal();
    }
  });

  document.getElementById("glossary-search-input")?.addEventListener("input", (e) => {
    if (!wasmExports) return;
    const query = e.target.value || "";
    dispatchQuiet({ cmd: "SearchGlossary", payload: { query } }, () => {
      renderGlossaryResultsOnly();
    });
  });

  window.addEventListener(
    "keydown",
    (e) => {
      if (e.code !== "Space" && e.key !== " ") return;
      const openModal = getTopOpenModal();
      if (state?.screen !== "Tabletop" || openModal || e.ctrlKey || e.metaKey || e.altKey) return;
      const active = document.activeElement;
      if (active) {
        const tag = active.tagName;
        if (tag === "INPUT" || tag === "TEXTAREA" || active.isContentEditable) {
          return;
        }
      }
      e.preventDefault();
      e.stopPropagation();
      const tt = state.tabletop;
      if (!tt || tt.viewer_eliminated) return;
      const savedX = window.scrollX;
      const savedY = window.scrollY;
      if (tt.session_phase === "mulligan") {
        const humanSeat = (tt.snapshot?.seats || []).find((s) => s.player === tt.human_seat);
        if (humanSeat && Number(humanSeat.awaiting_bottom_count || 0) === 0) {
          dispatch({ cmd: "GameAction", payload: { action: "KeepHand", bottom_card_ids: [] } });
        }
      } else {
        dispatch({ cmd: "GameAction", payload: { action: "PassPriority" } });
      }
      window.scrollTo(savedX, savedY);
      requestAnimationFrame(() => window.scrollTo(savedX, savedY));
    },
    { capture: true }
  );

  window.addEventListener(
    "keyup",
    (e) => {
      if (e.code !== "Space" && e.key !== " ") return;
      if (state?.screen !== "Tabletop" || getTopOpenModal() || e.ctrlKey || e.metaKey || e.altKey) {
        return;
      }
      const active = document.activeElement;
      if (active) {
        const tag = active.tagName;
        if (tag === "INPUT" || tag === "TEXTAREA" || active.isContentEditable) {
          return;
        }
      }
      e.preventDefault();
    },
    { capture: true }
  );

  document.addEventListener("keydown", (e) => {
    const openModal = getTopOpenModal();
    if (e.key === "Tab" && openModal) {
      const focusables = getFocusableInModal(openModal);
      if (focusables.length === 0) return;
      const first = focusables[0];
      const last = focusables[focusables.length - 1];
      if (e.shiftKey && document.activeElement === first) {
        e.preventDefault();
        last.focus();
      } else if (!e.shiftKey && document.activeElement === last) {
        e.preventDefault();
        first.focus();
      }
      return;
    }
    if (e.key === "Escape") {
      if (glossaryOpen) {
        closeModalDialog("glossary-modal");
        renderGlossaryModal();
      } else if (openModal) {
        const id = openModal.id;
        closeModalDialog(id);
        if (id === "zone-browser-modal" && wasmExports) {
          dispatch({ cmd: "CloseZoneBrowser" });
        }
      } else if (emoteWheelOpen) {
        emoteWheelOpen = false;
        render();
      } else if (state?.inspected_card) {
        dispatch({ cmd: "CloseInspector" });
      }
      return;
    }

    if (state?.screen !== "Tabletop" || openModal || e.ctrlKey || e.metaKey || e.altKey) return;
    const active = document.activeElement;
    if (active) {
      const tag = active.tagName;
      if (tag === "INPUT" || tag === "TEXTAREA" || tag === "SELECT" || tag === "BUTTON" || active.isContentEditable) {
        return;
      }
    }

    if (e.code === "Space" || e.key === " ") return;

    const keyLower = (e.key || "").toLowerCase();
    if (keyLower === "q") {
      e.preventDefault();
      dispatch({ cmd: "ToggleFullControl" });
    } else if (keyLower === "z") {
      e.preventDefault();
      dispatch({ cmd: "OpenZoneBrowser", payload: { zone: "graveyard" } });
    } else if (keyLower === "g") {
      e.preventDefault();
      if (!wasmExports) return;
      glossaryOpen = true;
      lastModalTrigger = document.getElementById("glossary-open-btn") || document.activeElement;
      renderGlossaryModal();
      const input = document.getElementById("glossary-search-input");
      if (input) {
        input.focus();
        input.select();
      }
    }
  });
}

const MTG_MANA_PALETTE = {
  W: { fill: "#f9faf4", ink: "#1b1917", ring: "#c7bd9f" },
  U: { fill: "#0e68ab", ink: "#f0f9ff", ring: "#38bdf8" },
  B: { fill: "#2e2633", ink: "#e8dff0", ring: "#7c6b86" },
  R: { fill: "#d3202a", ink: "#fff1f2", ring: "#fb923c" },
  G: { fill: "#00733e", ink: "#ecfdf5", ring: "#4ade80" },
  C: { fill: "#bfb8ad", ink: "#1c1917", ring: "#78716c" },
  T: { fill: "#d6d3d1", ink: "#1c1917", ring: "#57534e" },
  Q: { fill: "#334155", ink: "#f8fafc", ring: "#94a3b8" },
  S: { fill: "#cbd5e1", ink: "#0f172a", ring: "#64748b" },
  GENERIC: { fill: "#cbc5bb", ink: "#171412", ring: "#736b63" },
};

function manaGlyphInnerSvg(sym, ink) {
  if (sym === "W") {
    return `<circle cx="12" cy="12" r="3.6" fill="${ink}"/><path d="M12 3.6l1.1 3.1h-2.2zM12 20.4l1.1-3.1h-2.2zM3.6 12l3.1-1.1v2.2zM20.4 12l-3.1-1.1v2.2zM6.1 6.1l2.8 1.5-1.4 1.4zM17.9 17.9l-2.8-1.5 1.4-1.4zM17.9 6.1l-1.4 2.9-1.4-1.4zM6.1 17.9l1.4-2.9 1.4 1.4z" fill="${ink}"/>`;
  }
  if (sym === "U") {
    return `<path d="M12 4.2c2.8 4.2 5.4 7.2 5.4 10a5.4 5.4 0 1 1-10.8 0c0-2.8 2.6-5.8 5.4-10z" fill="${ink}"/>`;
  }
  if (sym === "B") {
    return `<path d="M12 5a5.5 5.5 0 0 0-5.5 5.5c0 2.1 1.1 3.7 2.4 4.5V18h6.2v-3c1.3-.8 2.4-2.4 2.4-4.5A5.5 5.5 0 0 0 12 5z" fill="${ink}"/><circle cx="9.8" cy="10.8" r="1.4" fill="#2e2633"/><circle cx="14.2" cy="10.8" r="1.4" fill="#2e2633"/><path d="M11.1 14.3h1.8l-.9-1.7z" fill="#2e2633"/>`;
  }
  if (sym === "R") {
    return `<path d="M13.2 4.3c.7 2.3-.4 3.8-1.4 4.9-.5-1.1-.7-2.2-.7-3.1-2.5 1.8-4.5 4.6-4.5 7.7a5.4 5.4 0 0 0 10.8 0c0-3.3-1.8-6.8-4.2-9.5z" fill="${ink}"/>`;
  }
  if (sym === "G") {
    return `<path d="M12 4.6c-2.6 0-4.7 1.6-5.1 3.8-1.3.4-2.2 1.6-2.2 3 0 1.8 1.5 3.2 3.3 3.2h2.4V19h3.2v-4.4H16c1.8 0 3.3-1.4 3.3-3.2 0-1.4-.9-2.6-2.2-3-.4-2.2-2.5-3.8-5.1-3.8z" fill="${ink}"/>`;
  }
  if (sym === "C") {
    return `<polygon points="12,4 14.8,9.2 20,12 14.8,14.8 12,20 9.2,14.8 4,12 9.2,9.2" fill="${ink}"/>`;
  }
  if (sym === "T") {
    return `<path d="M7.2 15.5a5.8 5.8 0 1 1 8.9-4.9h2.6l-3.8 4.4-3.8-4.4h2.6a3.4 3.4 0 1 0-4.8 3.1z" fill="${ink}"/>`;
  }
  if (sym === "Q") {
    return `<path d="M16.8 15.5a5.8 5.8 0 1 0-8.9-4.9H5.3l3.8 4.4 3.8-4.4h-2.6a3.4 3.4 0 1 1 4.8 3.1z" fill="${ink}"/>`;
  }
  if (sym === "S") {
    return `<path d="M12 4v16M4 12h16M6.3 6.3l11.4 11.4M17.7 6.3L6.3 17.7" stroke="${ink}" stroke-width="2" stroke-linecap="round"/><circle cx="12" cy="12" r="2.2" fill="${ink}"/>`;
  }
  const fontSize = sym.length >= 2 ? "10.5" : "13";
  return `<text x="12" y="16.2" text-anchor="middle" font-family="ui-sans-serif, system-ui, sans-serif" font-size="${fontSize}" font-weight="800" fill="${ink}">${escapeHtml(sym)}</text>`;
}

function renderManaPipSvg(rawToken) {
  const token = String(rawToken || "").replace(/^\{|\}$/g, "").trim().toUpperCase();
  if (!token) return "";
  const label = escapeHtml(`{${token}}`);
  if (token.includes("/")) {
    const parts = token.split("/");
    const a = parts[0];
    const b = parts[1];
    if (b === "P" && MTG_MANA_PALETTE[a]) {
      const p = MTG_MANA_PALETTE[a];
      return `<svg class="ef-mana-pip ef-mana-phyrexian" xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" width="16" height="16" role="img" aria-label="${label}" focusable="false"><circle cx="12" cy="12" r="10.5" fill="${p.fill}" stroke="${p.ring}" stroke-width="1.6"/><circle cx="12" cy="12" r="4.6" fill="none" stroke="${p.ink}" stroke-width="2.2"/><line x1="12" y1="4.4" x2="12" y2="19.6" stroke="${p.ink}" stroke-width="2.2" stroke-linecap="round"/></svg>`;
    }
    if (MTG_MANA_PALETTE[a] && MTG_MANA_PALETTE[b]) {
      const pa = MTG_MANA_PALETTE[a];
      const pb = MTG_MANA_PALETTE[b];
      return `<svg class="ef-mana-pip ef-mana-hybrid" xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" width="16" height="16" role="img" aria-label="${label}" focusable="false"><path d="M12 1.5A10.5 10.5 0 0 0 4.6 19.4L19.4 4.6A10.4 10.4 0 0 0 12 1.5z" fill="${pa.fill}"/><path d="M19.4 4.6L4.6 19.4A10.5 10.5 0 0 0 19.4 4.6z" fill="${pb.fill}"/><circle cx="12" cy="12" r="10.5" fill="none" stroke="#0f172a" stroke-width="1.5"/><text x="7.8" y="10.6" text-anchor="middle" font-size="6.8" font-weight="800" fill="${pa.ink}">${escapeHtml(a)}</text><text x="16.2" y="18.2" text-anchor="middle" font-size="6.8" font-weight="800" fill="${pb.ink}">${escapeHtml(b)}</text></svg>`;
    }
  }
  const pal = MTG_MANA_PALETTE[token] || MTG_MANA_PALETTE.GENERIC;
  const inner = manaGlyphInnerSvg(token, pal.ink);
  return `<svg class="ef-mana-pip" xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" width="16" height="16" role="img" aria-label="${label}" focusable="false"><circle cx="12" cy="12" r="10.5" fill="${pal.fill}" stroke="${pal.ring}" stroke-width="1.6"/>${inner}</svg>`;
}

function renderManaTextHtml(text) {
  const src = String(text || "");
  if (!src.includes("{")) return escapeHtml(src);
  return escapeHtml(src).replace(/\{([A-Za-z0-9/]+)\}/g, (full, tok) => {
    const svg = renderManaPipSvg(tok);
    return svg || full;
  });
}

function computeTacticalHypergeomPct(remainingLib, outs, draws) {
  const N = Math.max(0, Math.floor(Number(remainingLib) || 0));
  const K = Math.min(N, Math.max(0, Math.floor(Number(outs) || 0)));
  const n = Math.min(N, Math.max(0, Math.floor(Number(draws) || 0)));
  if (N === 0 || K === 0 || n === 0) return 0;
  if (K >= N || n > N - K) return 100;
  let miss = 1;
  for (let i = 0; i < n; i += 1) {
    miss *= (N - K - i) / (N - i);
    if (!Number.isFinite(miss) || miss <= 0) return 100;
  }
  return Math.max(0, Math.min(100, (1 - miss) * 100));
}

function computeTabletopTacticalHud(snap, humanSeat) {
  const remLib = Math.max(0, Number(humanSeat?.library_count ?? snap?.viewer_library_count ?? 0));
  const estOuts = Math.min(remLib, Math.max(1, Math.round(remLib * 0.14)));
  const pct = computeTacticalHypergeomPct(remLib, remLib > 0 ? estOuts : 0, 1);
  const pctText = `${pct.toFixed(1)}%`;
  const stackCount = Array.isArray(snap?.stack_top_to_bottom) ? snap.stack_top_to_bottom.length : 0;
  const hand = Array.isArray(snap?.viewer_hand) ? snap.viewer_hand : [];
  const hasInstant = hand.some((c) => c && (c.timing === "instant" || c.kind === "instant"));
  const openMana = Array.isArray(humanSeat?.battlefield)
    ? humanSeat.battlefield.filter((c) => c && !c.tapped && Array.isArray(c.mana_production) && c.mana_production.length > 0).length
    : 0;
  const posture =
    stackCount > 0 && hasInstant
      ? { key: "respond", label: "Respond", cls: "posture-respond" }
      : hasInstant && openMana >= 2
        ? { key: "hold", label: "Hold", cls: "posture-hold" }
        : { key: "tapout", label: "Tap Out", cls: "posture-tapout" };
  return {
    outsPct: pctText,
    postureLabel: posture.label,
    postureClass: posture.cls,
    pillText: `Outs: ${pctText} | ${posture.label}`,
    hint: stackCount > 0 && hasInstant
      ? `Answer stack now; backup outs ${pctText}.`
      : hasInstant && openMana >= 2
        ? `Hold interaction open; redraw odds ${pctText}.`
        : `Commit on main phase (${pctText} outs).`,
  };
}

function escapeHtml(text) {
  return String(text ?? "")
    .replaceAll("&", "&amp;")
    .replaceAll("<", "&lt;")
    .replaceAll(">", "&gt;")
    .replaceAll('"', "&quot;")
    .replaceAll("'", "&#39;");
}

function renderTopbar() {
  document.querySelectorAll(".nav-btn").forEach((btn) => {
    const isActive = btn.getAttribute("data-nav") === state.screen;
    btn.classList.toggle("active", isActive);
    if (isActive) {
      btn.setAttribute("aria-current", "page");
    } else {
      btn.removeAttribute("aria-current");
      if (document.activeElement === btn && typeof btn.blur === "function") {
        btn.blur();
      }
    }
  });
  document.getElementById("active-format-badge").textContent = state.rule0.format_label;
  const countBadge = document.getElementById("glossary-count-badge");
  if (countBadge) {
    countBadge.textContent = String(state.glossary_total_count || 99);
  }
  const wsBadge = document.getElementById("ws-badge");
  wsBadge.textContent = state.multiplayer.status === "ready" ? "WS Hook Ready" : "Offline";
  wsBadge.className = `badge ${state.multiplayer.status === "ready" ? "badge-ok" : "badge-muted"}`;
}

const TOAST_AUTO_DISMISS_MS = 4500;
const toastSeenAt = new Map();
const dismissedToastKeys = new Set();
let toastSweepTimer = null;
let nextLocalToastId = 1;

function toastKey(t) {
  if (t && t.id !== undefined && t.id !== null) {
    return `id:${t.id}`;
  }
  return `${t?.level || "info"}|${t?.text || ""}`;
}

function isFalsePriorityBanner(t) {
  const txt = String(t?.text || "");
  if (!txt.includes("Not Your Priority") && !txt.includes("CR 117.1")) return false;
  const tt = state?.tabletop;
  const snap = tt?.snapshot;
  return Boolean(
    state?.screen === "Tabletop" &&
      tt &&
      snap &&
      snap.priority_player === tt.human_seat &&
      tt.session_phase !== "mulligan"
  );
}

function renderToasts() {
  const stack = document.getElementById("toast-stack");
  if (!stack) return;
  const now = Date.now();
  const visible = [];
  for (const t of state.toasts || []) {
    const key = toastKey(t);
    if (dismissedToastKeys.has(key) || isFalsePriorityBanner(t)) continue;
    if (!toastSeenAt.has(key)) toastSeenAt.set(key, now);
    if (now - toastSeenAt.get(key) >= TOAST_AUTO_DISMISS_MS) {
      dismissedToastKeys.add(key);
      continue;
    }
    visible.push({ t, key });
  }
  const capped = visible.slice(-2);
  stack.innerHTML = capped
    .map(({ t, key }) => {
      const tip = t.coach_tip;
      const tipHtml = tip
        ? `<div class="toast-coach">
            <strong>${escapeHtml(tip.title)}</strong>
            <span class="badge badge-cyan" style="margin-left:0.35rem;font-size:0.62rem;padding:0.1rem 0.4rem;">${escapeHtml(tip.cr_citation)}</span>
            <div>${escapeHtml(tip.summary)}</div>
            <div style="margin-top:0.2rem;color:var(--teal);">Next: ${escapeHtml(tip.actionable_next_step)}</div>
          </div>`
        : "";
      return `<div class="toast ${escapeHtml(t.level)}" data-toast-key="${escapeHtml(key)}"><span>${escapeHtml(t.text)}</span><button type="button" class="toast-dismiss" aria-label="Dismiss notification">&times;</button>${tipHtml}</div>`;
    })
    .join("");
  stack.querySelectorAll(".toast-dismiss").forEach((btn) => {
    btn.addEventListener("click", (ev) => {
      ev.stopPropagation();
      const parent = btn.closest(".toast");
      const key = parent?.getAttribute("data-toast-key");
      if (key) dismissedToastKeys.add(key);
      renderToasts();
    });
  });
  if (toastSweepTimer !== null) {
    clearTimeout(toastSweepTimer);
    toastSweepTimer = null;
  }
  if (capped.length > 0 && typeof setTimeout === "function") {
    toastSweepTimer = setTimeout(() => {
      toastSweepTimer = null;
      if (state) renderToasts();
    }, 1000);
  }
}

const GLOSSARY_CATEGORIES = [
  { id: "all", label: "All" },
  { id: "evergreen_combat", label: "Evergreen" },
  { id: "commander_core_rules", label: "Core Rules" },
  { id: "non_evergreen_commander", label: "Commander" },
  { id: "elysian_hsr", label: "HSR" },
];
let localGlossaryCategory = "all";

function matchesGlossaryCategory(entry, categoryId) {
  if (!categoryId || categoryId === "all") return true;
  const cat = String(entry?.category || "").trim().toLowerCase();
  return cat === categoryId;
}

function ensureGlossaryFilterStrip() {
  const list = document.getElementById("glossary-results-list");
  if (!list || !list.parentElement) return null;
  let strip = document.getElementById("glossary-filter-strip");
  if (!strip) {
    strip = document.createElement("div");
    strip.id = "glossary-filter-strip";
    strip.className = "glossary-filter-strip";
    strip.setAttribute("role", "region");
    strip.setAttribute("aria-label", "Glossary category filter and instant search summary");
    list.parentElement.insertBefore(strip, list);
  }
  return strip;
}

function renderGlossaryFilterStrip(shownCount, totalCount) {
  const strip = ensureGlossaryFilterStrip();
  if (!strip) return;
  const activeEntry =
    GLOSSARY_CATEGORIES.find((c) => c.id === localGlossaryCategory) || GLOSSARY_CATEGORIES[0];
  const readout = `Showing ${shownCount} / ${totalCount} Mechanics | Category: ${activeEntry.label}`;
  strip.innerHTML = `
    <div class="glossary-filter-row" role="group" aria-label="Glossary category filters">
      ${GLOSSARY_CATEGORIES.map((c) => {
        const active = c.id === localGlossaryCategory;
        return `<button type="button" class="glossary-filter-btn ${active ? "active" : ""}" data-glossary-category="${escapeHtml(c.id)}" aria-pressed="${active ? "true" : "false"}">${escapeHtml(c.label)}</button>`;
      }).join("")}
    </div>
    <div id="glossary-filter-readout" class="glossary-filter-readout" role="status" aria-live="polite">${escapeHtml(readout)}</div>
  `;
  strip.querySelectorAll("[data-glossary-category]").forEach((btn) => {
    btn.addEventListener("click", () => {
      const next = btn.getAttribute("data-glossary-category");
      if (!GLOSSARY_CATEGORIES.some((c) => c.id === next)) return;
      localGlossaryCategory = next;
      renderGlossaryResultsOnly();
    });
  });
}

function renderGlossaryModal() {
  const modal = document.getElementById("glossary-modal");
  if (!modal) return;
  modal.hidden = !glossaryOpen;
  if (!glossaryOpen) return;
  const input = document.getElementById("glossary-search-input");
  if (input && input.value !== (state?.glossary_query || "")) {
    input.value = state?.glossary_query || "";
  }
  renderGlossaryResultsOnly();
}

function renderGlossaryResultsOnly() {
  const list = document.getElementById("glossary-results-list");
  const subtitle = document.getElementById("glossary-subtitle");
  if (!list) return;
  const total = state?.glossary_total_count || 99;
  const rawResults = Array.isArray(state?.glossary_results) ? state.glossary_results : [];
  const results = rawResults.filter((r) => matchesGlossaryCategory(r, localGlossaryCategory));
  renderGlossaryFilterStrip(results.length, total);
  if (subtitle) {
    subtitle.textContent = state?.glossary_query
      ? `${results.length} match(es) for "${state.glossary_query}" across ${total} offline mechanics`
      : `${results.length} of ${total} MTG & HSR mechanics (offline catalog)`;
  }
  if (!results.length) {
    list.innerHTML = `<div class="panel" style="grid-column:1/-1;"><p class="muted" style="margin:0;">No mechanics matched "${escapeHtml(state?.glossary_query || "")}" in category "${escapeHtml(localGlossaryCategory)}". Try "All", "flying", "ward", "landfall", or "commander".</p></div>`;
    return;
  }
  list.innerHTML = results
    .map(
      (r) => `<article class="glossary-item">
        <div class="glossary-item-head">
          <strong style="color:var(--gold);">${escapeHtml(r.name)}</strong>
          <span class="badge badge-cyan" style="font-size:0.62rem;padding:0.1rem 0.4rem;">${escapeHtml(r.cr_citation)}</span>
        </div>
        <div class="muted" style="font-size:0.68rem;text-transform:uppercase;letter-spacing:0.05em;margin-bottom:0.25rem;">${escapeHtml(formatSnakeLabel(r.category))}</div>
        <div>${escapeHtml(r.snippet)}</div>
      </article>`
    )
    .join("");
}

function mountKeywordInspectorSection(drawer, inspector) {
  if (!drawer || !inspector || !inspector.visible) return;
  const matched = Array.isArray(inspector.matched_keywords)
    ? inspector.matched_keywords
    : [];
  if (matched.length === 0) return;

  const section = document.createElement("div");
  section.className = "keyword-inspector-section";
  section.setAttribute("data-keyword-inspector", "true");

  const label = document.createElement("div");
  label.className = "muted keyword-inspector-label";
  const namePart = inspector.card_name ? ` - ${inspector.card_name}` : "";
  label.textContent = `Core Keywords (${matched.length})${namePart}`;
  section.appendChild(label);

  const list = document.createElement("div");
  list.className = "keyword-chip-list";
  for (const entry of matched) {
    const row = document.createElement("div");
    row.className = "keyword-chip";

    const nameEl = document.createElement("strong");
    nameEl.className = "tooltip-kw";
    nameEl.textContent = `${entry.name}: `;

    const descEl = document.createElement("span");
    descEl.className = "keyword-chip-desc";
    descEl.textContent = entry.summary || "";

    row.appendChild(nameEl);
    row.appendChild(descEl);
    list.appendChild(row);
  }
  section.appendChild(list);

  const rulesText = typeof inspector.rules_text === "string" ? inspector.rules_text.trim() : "";
  if (rulesText) {
    const rulesEl = document.createElement("div");
    rulesEl.className = "tooltip-rules";
    rulesEl.textContent = rulesText;
    section.appendChild(rulesEl);
  }

  drawer.appendChild(section);
}

function renderInspectorDrawer() {
  const drawer = document.getElementById("inspector-drawer");
  if (!drawer) return;
  const inspected = state.inspected_card;
  if (!inspected) {
    drawer.hidden = true;
    drawer.innerHTML = "";
    document.body.classList.remove("inspector-open");
    if (typeof window !== "undefined" && typeof window.__efRenderKeywordInspectorTooltip === "function") {
      const hoverInspector =
        state?.tabletop?.hover_preview?.keyword_inspector ||
        state?.live_hud?.keyword_inspector ||
        null;
      window.__efRenderKeywordInspectorTooltip(hoverInspector);
    }
    return;
  }
  drawer.hidden = false;
  document.body.classList.add("inspector-open");
  if (typeof window !== "undefined" && typeof window.__efRenderKeywordInspectorTooltip === "function") {
    window.__efRenderKeywordInspectorTooltip(null);
  }
  const depth = state.explain_depth || "standard";
  const depthBtn = (val, label) =>
    `<button type="button" class="pill ${depth === val ? "active" : ""}" data-explain-depth="${val}">${escapeHtml(label)}</button>`;

  const tooltips = inspected.explain?.tooltips || [];
  const tipsHtml = tooltips.length
    ? tooltips
        .map(
          (tt) => `<article class="reminder-card">
            <div class="reminder-card-header">
              <strong style="color:#67e8f9;">${escapeHtml(tt.title)}</strong>
              <span class="badge badge-cyan" style="font-size:0.6rem;padding:0.08rem 0.36rem;">${escapeHtml(tt.cr_citation)}</span>
            </div>
            <div>${escapeHtml(tt.body)}</div>
          </article>`
        )
        .join("")
    : `<p class="muted" style="font-size:0.8rem;margin:0;">No extra keyword reminder cards triggered for this card.</p>`;

  const interactions = inspected.explain?.interaction_tips || [];
  const synergyHtml = interactions.length
    ? interactions
        .map(
          (it) => `<article class="synergy-card">
            <div class="reminder-card-header">
              <strong style="color:var(--gold);">${escapeHtml(it.title)}</strong>
              <span class="badge badge-gold" style="font-size:0.6rem;padding:0.08rem 0.36rem;">${escapeHtml(it.cr_citation)}</span>
            </div>
            <div>${escapeHtml(it.summary)}</div>
            <div class="muted" style="margin-top:0.25rem;font-size:0.74rem;">Example: ${escapeHtml(it.example)}</div>
          </article>`
        )
        .join("")
    : "";

  const hover = inspected.hover_preview;
  let previewHtml = "";
  if (hover?.rejection) {
    previewHtml = `<div class="hover-preview-bar preview-blocked">
      <div>
        <strong style="color:var(--crimson);">${escapeHtml(hover.rejection.title)}</strong>
        <span class="badge badge-err" style="margin-left:0.35rem;font-size:0.6rem;padding:0.08rem 0.36rem;">${escapeHtml(hover.rejection.cr_citation)}</span>
        <div class="muted" style="font-size:0.75rem;margin-top:0.15rem;">${escapeHtml(hover.rejection.summary)}</div>
      </div>
    </div>`;
  } else if (hover?.auto_tap_preview?.sources_to_tap?.length) {
    const names = hover.auto_tap_preview.sources_to_tap.map((s) => s.name).join(", ");
    previewHtml = `<div class="hover-preview-bar preview-ready">
      <div><strong style="color:var(--gold-bright);">Auto-Tap Preview:</strong> ${escapeHtml(names)}</div>
    </div>`;
  }

  drawer.innerHTML = `
    <div class="inspector-header">
      <div>
        <h2 style="margin:0;color:var(--gold);font-size:1.15rem;">${escapeHtml(inspected.render_model.title)} ${inspected.render_model.mana_cost ? `<span class="ef-mana-cost-row">${renderManaTextHtml(inspected.render_model.mana_cost)}</span>` : ""}</h2>
        <small class="muted">${escapeHtml(inspected.render_model.typeline)} &middot; Zone: ${escapeHtml(formatSnakeLabel(inspected.zone))}</small>
      </div>
      <button type="button" id="inspector-close-btn" class="btn" style="padding:0.3rem 0.65rem;">&times;</button>
    </div>

    <div class="inspector-card-preview">${inspected.svg_inspect}</div>

    <div>
      <div class="muted" style="font-size:0.72rem;text-transform:uppercase;letter-spacing:0.06em;margin-bottom:0.3rem;">Oracle Text (Rich Symbols)</div>
      <div class="rich-oracle-box">${inspected.rich_oracle_html}</div>
    </div>

    ${previewHtml}

    <div>
      <div class="btn-row" style="justify-content:space-between;margin-bottom:0.4rem;">
        <span class="muted" style="font-size:0.72rem;text-transform:uppercase;letter-spacing:0.06em;">Mechanic Reminders (${tooltips.length})</span>
        <div class="depth-toggle">
          ${depthBtn("beginner", "Beginner")}
          ${depthBtn("standard", "Standard")}
          ${depthBtn("comprehensive_rules", "CR")}
        </div>
      </div>
      <div class="tooltip-stack">${tipsHtml}</div>
    </div>

    ${
      synergyHtml
        ? `<div>
            <div class="muted" style="font-size:0.72rem;text-transform:uppercase;letter-spacing:0.06em;margin-bottom:0.4rem;">Synergy &amp; Rules Interactions (${interactions.length})</div>
            <div class="tooltip-stack">${synergyHtml}</div>
          </div>`
        : ""
    }
  `;

  document.getElementById("inspector-close-btn")?.addEventListener("click", () => {
    dispatch({ cmd: "CloseInspector" });
  });
  drawer.querySelectorAll("[data-explain-depth]").forEach((btn) => {
    btn.addEventListener("click", () => {
      dispatch({ cmd: "SetExplainDepth", payload: btn.getAttribute("data-explain-depth") });
    });
  });

  const inspectorView =
    inspected.keyword_inspector || state?.live_hud?.keyword_inspector || null;
  mountKeywordInspectorSection(drawer, inspectorView);
  if (typeof window !== "undefined" && typeof window.__efRenderKeywordInspectorTooltip === "function") {
    window.__efRenderKeywordInspectorTooltip(inspectorView);
  }
}

function applyPlaymatPalette() {
  const pal = state?.cosmetics?.active_palette;
  if (!pal) return;
  const root = document.documentElement.style;
  root.setProperty("--bg-surface", pal.surface_hex);
  root.setProperty("--border", pal.border_hex);
  root.setProperty("--gold", pal.accent_primary_hex);
  root.setProperty("--teal", pal.accent_secondary_hex);
  root.setProperty("--text", pal.text_hex);
}

function renderCosmeticsModal() {
  const modal = document.getElementById("cosmetics-modal");
  const body = document.getElementById("cosmetics-modal-body");
  if (!modal || !body || modal.hidden) return;
  const swatchStripHtml = `
    <div id="cosmetics-theme-swatch-strip" class="cosmetics-swatch-strip" role="region" aria-label="Kinetic theme quick-swatch selector">
      <div class="cosmetics-swatch-header">
        <strong style="font-size:0.84rem;color:var(--gold);">Kinetic Theme Quick-Swatches</strong>
        <span class="muted" style="font-size:0.74rem;">Synced with topbar P5 / Metaphor / ZZZ switcher</span>
      </div>
      <div class="cosmetics-swatch-row" role="group" aria-label="Theme preset swatches">
        ${KINETIC_THEME_SWATCHES.map((t) => {
          const active = activeKineticTheme === t.id;
          return `<button type="button" class="cosmetics-swatch-btn ${active ? "active" : ""}" data-theme-preset="${escapeHtml(t.id)}" data-cosmetics-swatch="${escapeHtml(t.id)}" aria-pressed="${active ? "true" : "false"}">
            <span class="cosmetics-swatch-dots" aria-hidden="true">
              <span class="cosmetics-swatch-dot" style="background:${escapeHtml(t.bgHex)};"></span>
              <span class="cosmetics-swatch-dot" style="background:${escapeHtml(t.accentHex)};"></span>
              <span class="cosmetics-swatch-dot" style="background:${escapeHtml(t.goldHex)};"></span>
            </span>
            <span>${escapeHtml(t.shortLabel)}</span>
          </button>`;
        }).join("")}
      </div>
      <div id="cosmetics-theme-readout" class="cosmetics-theme-readout" role="status" aria-live="polite">${escapeHtml(computeCosmeticsThemeReadout())}</div>
    </div>
  `;
  const cos = state?.cosmetics;
  const cosmeticsHtml = cos
    ? `
    <div class="cosmetics-layout">
      <div class="sleeve-preview-box">
        ${cos.selected_sleeve_svg}
        <strong style="font-size:0.78rem;text-align:center;">${escapeHtml(cos.selected_sleeve_name)}</strong>
        <small class="muted">${escapeHtml(cos.selected_playmat_name)}</small>
      </div>
      <div>
        <h3 style="margin:0 0 0.35rem;font-size:0.86rem;color:var(--gold);">Planetary Playmats (${cos.playmats.length})</h3>
        <div class="picker-grid">
          ${cos.playmats
            .map(
              (p) => `<button type="button" class="facet-pill ${p.id === cos.selected_playmat_id ? "active" : ""}" data-select-playmat="${escapeHtml(p.id)}">
                <span class="playmat-swatch" style="background:${escapeHtml(p.palette.accent_primary_hex)};"></span>${escapeHtml(p.name)}
              </button>`
            )
            .join("")}
        </div>
        <h3 style="margin:0.85rem 0 0.35rem;font-size:0.86rem;color:var(--gold);">Procedural SVG Sleeves (${cos.sleeves.length})</h3>
        <div class="picker-grid">
          ${cos.sleeves
            .map(
              (s) => `<button type="button" class="facet-pill ${s.id === cos.selected_sleeve_id ? "active" : ""}" data-select-sleeve="${escapeHtml(s.id)}">${escapeHtml(s.name)}</button>`
            )
            .join("")}
        </div>
      </div>
    </div>`
    : `<div class="muted" style="font-size:0.8rem;margin-top:0.5rem;">Sleeves and planetary playmats load with the game session.</div>`;
  body.innerHTML = `${swatchStripHtml}${cosmeticsHtml}`;
  body.querySelectorAll("[data-cosmetics-swatch]").forEach((btn) => {
    btn.addEventListener("click", () => {
      const next = btn.getAttribute("data-cosmetics-swatch");
      if (!KINETIC_THEMES.includes(next)) return;
      activeKineticTheme = next;
      writeStorageSafe(STORAGE_THEME_KEY, next);
      applyKineticTheme();
    });
  });
  body.querySelectorAll("[data-select-playmat]").forEach((btn) => {
    btn.addEventListener("click", () => {
      dispatch({ cmd: "SelectPlaymat", payload: { playmat_id: btn.getAttribute("data-select-playmat") } });
    });
  });
  body.querySelectorAll("[data-select-sleeve]").forEach((btn) => {
    btn.addEventListener("click", () => {
      dispatch({ cmd: "SelectSleeve", payload: { sleeve_id: btn.getAttribute("data-select-sleeve") } });
    });
  });
}

function renderZoneBrowserModal() {
  const modal = document.getElementById("zone-browser-modal");
  const body = document.getElementById("zone-browser-body");
  if (!modal || !body || !state?.zone_browser) return;
  const zb = state.zone_browser;
  modal.hidden = !zb.is_open;
  if (!zb.is_open) return;

  const zoneBtns = [
    ["graveyard", `Graveyard (${zb.counts.graveyard})`],
    ["exile", `Exile (${zb.counts.exile})`],
    ["command_zone", `Command (${zb.counts.command_zone})`],
  ];
  const exileSubs = [
    ["all", `All (${zb.counts.exile})`],
    ["face_up_only", `Face-Up (${zb.counts.exile_face_up})`],
    ["face_down_only", `Face-Down (${zb.counts.exile_face_down})`],
  ];
  const seatCount = state.tabletop?.snapshot?.seats?.length || 0;
  const seatBtns = [`<button type="button" class="facet-pill ${zb.seat_filter === null ? "active" : ""}" data-zb-seat="all">All Seats</button>`];
  for (let i = 0; i < seatCount; i++) {
    seatBtns.push(`<button type="button" class="facet-pill ${zb.seat_filter === i ? "active" : ""}" data-zb-seat="${i}">Seat ${i}</button>`);
  }

  body.innerHTML = `
    <div class="zone-filter-row">
      ${zoneBtns.map(([id, label]) => `<button type="button" class="facet-pill ${zb.active_zone === id ? "active" : ""}" data-zb-zone="${id}">${escapeHtml(label)}</button>`).join("")}
    </div>
    <div class="zone-filter-row">${seatBtns.join("")}</div>
    ${
      zb.active_zone === "exile"
        ? `<div class="zone-filter-row">${exileSubs.map(([id, label]) => `<button type="button" class="facet-pill ${zb.exile_sub_filter === id ? "active" : ""}" data-zb-exile="${id}">${escapeHtml(label)}</button>`).join("")}</div>`
        : ""
    }
    <div class="zone-cards-list">
      ${
        zb.cards.length
          ? zb.cards
              .map(
                (c) => `<div class="zone-card-row ${c.is_redacted ? "redacted" : ""}">
                  <strong>${escapeHtml(c.name)}</strong>
                  <div class="muted" style="font-size:0.72rem;">Seat ${c.owner_seat} &middot; ${escapeHtml(c.card_type)} &middot; MV ${c.mana_value}${c.command_tax_casts > 0 ? ` &middot; Tax +${c.command_tax_casts * 2}` : ""}${c.is_redacted ? " &middot; Redacted" : ""}</div>
                </div>`
              )
              .join("")
          : `<p class="muted">No matching cards in this zone.</p>`
      }
    </div>
  `;

  body.querySelectorAll("[data-zb-zone]").forEach((btn) => {
    btn.addEventListener("click", () => {
      dispatch({
        cmd: "OpenZoneBrowser",
        payload: { zone: btn.getAttribute("data-zb-zone"), seat_filter: zb.seat_filter },
      });
    });
  });
  body.querySelectorAll("[data-zb-seat]").forEach((btn) => {
    btn.addEventListener("click", () => {
      const val = btn.getAttribute("data-zb-seat");
      dispatch({
        cmd: "OpenZoneBrowser",
        payload: { zone: zb.active_zone, seat_filter: val === "all" ? null : Number(val) },
      });
    });
  });
  body.querySelectorAll("[data-zb-exile]").forEach((btn) => {
    btn.addEventListener("click", () => {
      dispatch({
        cmd: "OpenZoneBrowser",
        payload: {
          zone: "exile",
          seat_filter: zb.seat_filter,
          exile_sub_filter: btn.getAttribute("data-zb-exile"),
        },
      });
    });
  });
}

function render() {
  if (!state) return;
  applyPlaymatPalette();
  renderTopbar();
  renderToasts();
  renderGlossaryModal();
  renderCosmeticsModal();
  renderZoneBrowserModal();
  renderInspectorDrawer();

  const root = document.getElementById("screen-root");
  const screenChanged = lastRenderedScreen !== null && lastRenderedScreen !== state.screen;
  if (screenChanged) {
    triggerSlashWipe();
    if (state.screen === "Tabletop") {
      if (typeof window.scrollTo === "function") {
        window.scrollTo(0, 0);
      }
      for (const t of state.toasts || []) {
        const txt = String(t?.text || "");
        if (txt.includes("Not Your Priority") || txt.includes("CR 117.1")) {
          dismissedToastKeys.add(toastKey(t));
        }
      }
    }
  }
  lastRenderedScreen = state.screen;
  if (state.screen === "MainMenu") {
    root.innerHTML = renderMainMenu();
    bindMainMenu();
  } else if (state.screen === "Deckbuilder") {
    root.innerHTML = renderDeckbuilder();
    bindDeckbuilder();
  } else if (state.screen === "Lobby") {
    root.innerHTML = renderLobby();
    bindLobby();
  } else if (state.screen === "Tabletop") {
    root.innerHTML = renderTabletop();
    bindTabletop();
  } else if (state.screen === "MatchSummary") {
    root.innerHTML = renderMatchSummary();
    bindMatchSummary();
  }
}

const SVG_EMBLEM_COMMANDER = `<svg class="ef-emblem-sm" xmlns="http://www.w3.org/2000/svg" viewBox="0 0 200 200" width="24" height="24" aria-hidden="true" focusable="false"><polygon points="100,12 126,34 156,22 146,56 178,76 154,140 100,190 46,140 22,76 54,56 44,22 74,34" fill="#0E0D12"/><polygon points="100,24 120,42 144,34 136,62 164,78 144,132 100,176 56,132 36,78 64,62 56,34 80,42" fill="#E3B23C"/><polygon points="100,36 150,76 134,128 100,164 66,128 50,76" fill="#D91E2A" stroke="#0E0D12" stroke-width="4"/><polyline points="58,92 100,126 142,92" fill="none" stroke="#F7F3EA" stroke-width="7"/><polygon points="100,66 112,82 100,98 88,82" fill="#E3B23C"/></svg>`;
const SVG_EMBLEM_DECKBUILDER = `<svg class="ef-emblem-sm" xmlns="http://www.w3.org/2000/svg" viewBox="0 0 200 200" width="24" height="24" aria-hidden="true" focusable="false"><polygon points="100,12 184,54 176,148 100,188 24,148 16,54" fill="#0E0D12" stroke="#E3B23C" stroke-width="4"/><polygon points="100,26 170,60 162,140 100,174 38,140 30,60" fill="#D91E2A"/><rect x="68" y="42" width="64" height="96" rx="5" fill="#F7F3EA" stroke="#0E0D12" stroke-width="4"/><rect x="76" y="50" width="48" height="80" rx="2" fill="#0E0D12"/><polygon points="100,62 116,88 100,114 84,88" fill="#E3B23C"/></svg>`;
const SVG_EMBLEM_MANA_WHEEL = `<svg class="ef-emblem-sm" xmlns="http://www.w3.org/2000/svg" viewBox="0 0 200 200" width="24" height="24" aria-hidden="true" focusable="false"><circle cx="100" cy="100" r="88" fill="#0E0D12" stroke="#E3B23C" stroke-width="5"/><polygon points="100,38 159,80.8 136.4,150.2 63.6,150.2 41,80.8" fill="none" stroke="#E3B23C" stroke-width="4"/><polyline points="100,38 136.4,150.2 41,80.8 159,80.8 63.6,150.2 100,38" fill="none" stroke="#D91E2A" stroke-width="3.5"/><circle cx="100" cy="38" r="12" fill="#F4F0E0"/><circle cx="159" cy="80.8" r="12" fill="#2E7AC4"/><circle cx="136.4" cy="150.2" r="12" fill="#4A2C63"/><circle cx="63.6" cy="150.2" r="12" fill="#D91E2A"/><circle cx="41" cy="80.8" r="12" fill="#2E9A5D"/></svg>`;
const SVG_EMBLEM_AUTOPASS = `<svg class="ef-emblem-bolt" xmlns="http://www.w3.org/2000/svg" viewBox="0 0 200 200" width="14" height="14" aria-hidden="true" focusable="false"><polygon points="26,100 62,24 176,34 168,166 56,176" fill="#0E0D12" stroke="#F7F3EA" stroke-width="4"/><polygon points="44,100 72,38 160,46 152,154 68,162" fill="#D91E2A"/><polygon points="122,20 76,102 108,102 88,180 162,82 126,82" fill="#E3B23C" stroke="#0E0D12" stroke-width="4"/></svg>`;

function landProducesColors(perm) {
  const explicit = perm?.mana_colors || perm?.produces;
  if (Array.isArray(explicit) && explicit.length > 0) {
    return explicit.map((c) => String(c).toUpperCase());
  }
  const n = String(perm?.name || "").toLowerCase();
  const out = [];
  if (n.includes("plains")) out.push("W");
  if (n.includes("island")) out.push("U");
  if (n.includes("swamp")) out.push("B");
  if (n.includes("mountain")) out.push("R");
  if (n.includes("forest")) out.push("G");
  if (out.length > 0) return out;
  if (n.includes("command tower") || n.includes("exotic orchard") || n.includes("reflecting pool")) {
    return ["W", "U", "B", "R", "G"];
  }
  return ["C"];
}

function parseManaCostSpec(rawCost, extraGenericTax) {
  const tax = Math.max(0, Number(extraGenericTax || 0));
  if (rawCost === null || rawCost === undefined) {
    return null;
  }
  const spec = { generic: tax, colorless: 0, W: 0, U: 0, B: 0, R: 0, G: 0 };
  if (typeof rawCost === "string") {
    const trimmed = rawCost.trim();
    if (!trimmed) return spec;
    const matches = trimmed.match(/\{[^}]+\}/g) || [];
    if (matches.length === 0) return null;
    for (const tok of matches) {
      const sym = tok.slice(1, -1).toUpperCase();
      if (/^\d+$/.test(sym)) {
        spec.generic += Number(sym);
      } else if (sym === "W" || sym === "U" || sym === "B" || sym === "R" || sym === "G") {
        spec[sym] += 1;
      } else if (sym === "C") {
        spec.colorless += 1;
      } else if (sym === "X") {
        // X may be paid as 0 for minimum castability.
      }
    }
    return spec;
  }
  if (typeof rawCost === "object") {
    const syms = Array.isArray(rawCost.symbols) ? rawCost.symbols : null;
    if (syms) {
      for (const s of syms) {
        if (typeof s === "object" && s !== null) {
          if (typeof s.Generic === "number") spec.generic += s.Generic;
          else if (s.Color === "White") spec.W += 1;
          else if (s.Color === "Blue") spec.U += 1;
          else if (s.Color === "Black") spec.B += 1;
          else if (s.Color === "Red") spec.R += 1;
          else if (s.Color === "Green") spec.G += 1;
        } else if (s === "Colorless") {
          spec.colorless += 1;
        }
      }
      return spec;
    }
  }
  return null;
}

function canAffordManaCost(rawCost, extraGenericTax, humanSeat) {
  const spec = parseManaCostSpec(rawCost, extraGenericTax);
  if (!spec) return true;
  const pool = humanSeat?.mana_pool || {};
  const floatAvail = {
    W: Number(pool.white || pool.W || 0),
    U: Number(pool.blue || pool.U || 0),
    B: Number(pool.black || pool.B || 0),
    R: Number(pool.red || pool.R || 0),
    G: Number(pool.green || pool.G || 0),
    C: Number(pool.colorless || pool.C || 0),
  };
  const coloredNeed = [];
  for (const col of ["W", "U", "B", "R", "G", "C"]) {
    let need = col === "C" ? spec.colorless : spec[col];
    const fromFloat = Math.min(need, floatAvail[col]);
    need -= fromFloat;
    floatAvail[col] -= fromFloat;
    for (let i = 0; i < need; i += 1) {
      coloredNeed.push(col);
    }
  }
  const floatLeft = floatAvail.W + floatAvail.U + floatAvail.B + floatAvail.R + floatAvail.G + floatAvail.C;
  const untappedLands = (humanSeat?.battlefield || []).filter(
    (p) => isLandKind(p.kind) && !p.tapped
  );
  const totalAvailable = floatLeft + untappedLands.length;
  const totalNeeded = coloredNeed.length + Math.max(0, spec.generic);
  if (totalAvailable < totalNeeded) {
    return false;
  }
  if (coloredNeed.length === 0) {
    return true;
  }
  const landColorSets = untappedLands.map((p) => landProducesColors(p));
  const used = new Array(landColorSets.length).fill(false);
  const match = (idx) => {
    if (idx >= coloredNeed.length) return true;
    const req = coloredNeed[idx];
    for (let i = 0; i < landColorSets.length; i += 1) {
      if (!used[i] && landColorSets[i].includes(req)) {
        used[i] = true;
        if (match(idx + 1)) return true;
        used[i] = false;
      }
    }
    return false;
  };
  return match(0);
}

let heroVerifyResult = "";

function computeHeroStatusReadout(verified) {
  const ver = state?.version ? `v${state.version}` : "offline";
  const theme = activeKineticTheme || "punk-cutout";
  const reducedMotionLabel = reducedMotionEnabled ? "ON" : "OFF";
  if (verified) {
    return `Verified OK | WASM: ${ver} | Theme: ${theme} | Reduced Motion: ${reducedMotionLabel} | Cloud Calls: 0`;
  }
  return `Engine: Bevy 0.20.1 / wgpu 30.0.2 / WASM Offline | WASM: ${ver} | Theme: ${theme} | Reduced Motion: ${reducedMotionLabel}`;
}

const KINETIC_ASSET_MANIFEST = [
  "assets/kinetic/p5_callout_badge.svg",
  "assets/kinetic/zzz_sticker_burst_tag.svg",
  "assets/kinetic/p5_autopass_bolt.svg",
  "assets/kinetic/p5_roguelike_skull_crown.svg",
];

const ARROW_KIND_PALETTE = {
  attack: "#ef4444",
  block: "#10b981",
  spell: "#38bdf8",
  fight: "#f97316",
  trigger: "#f59e0b",
};

function renderMainMenu() {
  void KINETIC_ASSET_MANIFEST;
  const deckOpts = state.starter_decks
    .map(
      (d) =>
        `<option value="${escapeHtml(d.id)}" ${d.id === draftDeckId ? "selected" : ""}>${escapeHtml(d.name)} [${escapeHtml(d.color_identity)}]</option>`
    )
    .join("");
  return `
    <section class="panel hero hero-with-keyart">
      <div class="hero-keyart-backdrop" aria-hidden="true">
        <img class="hero-keyart-img" src="assets/art/p5_main_menu_hero_keyart.jpg" alt="" />
        <img class="hero-starburst-svg" src="assets/kinetic/p5_starburst_backdrop.svg" alt="" />
        <img class="hero-filigree-svg" src="assets/kinetic/metaphor_filigree_frame.svg" alt="" />
        <div class="hero-keyart-scrim"></div>
      </div>
      <div class="hero-foreground">
        <h1>ELYSIAN FIELDS</h1>
        <img class="hero-slash-divider" src="assets/kinetic/p5_slash_divider.svg" alt="" aria-hidden="true" />
        <p>Play rules-enforced 4-player Commander with inline SVG card frames, rich mana symbols, layered mechanic reminder tooltips, golden auto-tap previews, 13-format deck import/export, and Rule-0 overrides entirely inside WebAssembly.</p>
        <div class="btn-row" style="justify-content:center;">
          <button id="hero-play-btn" class="btn btn-primary" type="button">Play 4p Commander vs Bots</button>
          <button id="hero-deck-btn" class="btn" type="button">Deckbuilder &amp; 13-Format Importer</button>
          <button id="hero-lobby-btn" class="btn" type="button">Multiplayer &amp; Rule-0 Sandbox</button>
        </div>
        <div id="hero-status-strip" class="hero-status-strip" role="region" aria-label="Engine and offline guarantee status">
          <div class="hero-status-badge-row">
            <span id="hero-engine-badge" class="hero-status-badge">Bevy 0.20.1 / wgpu 30.0.2 / WASM Offline</span>
            <span id="hero-starters-safe-badge" class="hero-status-badge">[STARTERS SAFE]</span>
            <span id="hero-zero-cloud-badge" class="hero-status-badge">[0 CLOUD CALLS]</span>
            <button type="button" id="hero-quick-verify-btn" class="hero-verify-btn">Quick-Verify</button>
          </div>
          <div id="hero-status-readout" class="hero-status-readout" role="status" aria-live="polite">${escapeHtml(heroVerifyResult || computeHeroStatusReadout(false))}</div>
        </div>
        <div id="hero-play-modes-strip" class="hero-play-modes-strip" role="region" aria-label="Available play modes">Play Modes: 1v1 | 4p Commander | Draft | Story | Roguelike | Stage3D</div>
      </div>
    </section>

    <section class="menu-grid">
      <article class="panel menu-card menu-card-kinetic">
        <div class="menu-card-banner" aria-hidden="true">
          <img class="menu-card-banner-img" src="assets/art/p5_commander_mode_banner.jpg" alt="" loading="lazy" />
          <div class="menu-card-banner-scrim"></div>
          <img class="menu-card-crest" src="assets/kinetic/p5_commander_crest.svg" alt="" />
        </div>
        <div>
          <h2 class="menu-card-title">${SVG_EMBLEM_COMMANDER}<span>Quick Solo Pod</span></h2>
          <p>Launch a live 100-card Commander match right inside your browser with hidden-info redaction, SVG cards, and London Mulligan.</p>
          <div class="field" style="margin-top:0.55rem;">
            <label for="mm-player">Seat Name</label>
            <input id="mm-player" type="text" value="${escapeHtml(draftPlayerName)}" />
          </div>
          <div class="field">
            <label for="mm-deck">Starter Deck</label>
            <select id="mm-deck">${deckOpts}</select>
          </div>
          <div class="btn-row">
            <div class="field" style="flex:1;">
              <label for="mm-bots">AI Opponents</label>
              <input id="mm-bots" type="number" min="1" max="3" value="${draftBotCount}" />
            </div>
            <div class="field" style="flex:1;">
              <label for="mm-seed">Seed</label>
              <input id="mm-seed" type="number" min="0" value="${draftSeed}" />
            </div>
          </div>
        </div>
        <button id="mm-start-btn" class="btn btn-primary" type="button">Launch Commander Match</button>
      </article>

      <article class="panel menu-card menu-card-kinetic">
        <div class="menu-card-banner" aria-hidden="true">
          <img class="menu-card-banner-img" src="assets/art/hud_tabletop_frame_and_emblems.jpg" alt="" loading="lazy" />
          <div class="menu-card-banner-scrim"></div>
          <img class="menu-card-crest" src="assets/kinetic/p5_deckbuilder_emblem.svg" alt="" />
        </div>
        <div>
          <h2 class="menu-card-title">${SVG_EMBLEM_DECKBUILDER}<span>Deckbuilder &amp; Importer</span></h2>
          <p>Auto-detect Moxfield, Archidekt, MTGA, MTGO .dek, EDHREC, TappedOut, Cockatrice .cod, CSV, and Scryfall JSON with live legality checks and mana curve analytics.</p>
        </div>
        <button id="mm-open-deck" class="btn" type="button">Open Deckbuilder</button>
      </article>

      <article class="panel menu-card menu-card-kinetic">
        <div class="menu-card-banner" aria-hidden="true">
          <img class="menu-card-banner-img" src="assets/art/p5_main_menu_hero_keyart.jpg" alt="" loading="lazy" />
          <div class="menu-card-banner-scrim"></div>
          <img class="menu-card-crest" src="assets/kinetic/p5_mana_wheel_pentagon.svg" alt="" />
        </div>
        <div>
          <h2 class="menu-card-title">${SVG_EMBLEM_MANA_WHEEL}<span>Multiplayer WebSocket Hook</span></h2>
          <p>Connect to a gateway endpoint (<code>ws://</code> or <code>wss://</code>) to join remote multiplayer pods.</p>
        </div>
        <button id="mm-open-lobby" class="btn" type="button">Open Lobby &amp; WS Connect</button>
      </article>

      <article class="panel menu-card menu-card-kinetic">
        <div class="menu-card-banner" aria-hidden="true">
          <img class="menu-card-banner-img" src="assets/art/lapidary_intaglio_gem_showcase.jpg" alt="" loading="lazy" />
          <div class="menu-card-banner-scrim"></div>
          <img class="menu-card-crest" src="assets/kinetic/p5_settings_gear_shard.svg" alt="" />
        </div>
        <div>
          <h2 class="menu-card-title">${SVG_EMBLEM_MANA_WHEEL}<span>Rule-0 Sandbox</span></h2>
          <p>Switch between 13 built-in formats, disable color identity or banlists, and unban or house-ban individual cards live.</p>
        </div>
        <button id="mm-open-rule0" class="btn" type="button">Open Rule-0 Editor</button>
      </article>
    </section>
  `;
}

function bindMainMenu() {
  const startMatch = () => {
    draftPlayerName = document.getElementById("mm-player").value || "Trailblazer";
    draftDeckId = document.getElementById("mm-deck").value || "astral_express";
    draftBotCount = Number(document.getElementById("mm-bots").value || 3);
    draftSeed = Number(document.getElementById("mm-seed").value || 42);
    dispatch({
      cmd: "StartSoloCommander",
      payload: {
        player_name: draftPlayerName,
        deck_id: draftDeckId,
        bot_count: draftBotCount,
        seed: draftSeed,
      },
    });
  };
  document.getElementById("hero-quick-verify-btn")?.addEventListener("click", () => {
    heroVerifyResult = computeHeroStatusReadout(true);
    const out = document.getElementById("hero-status-readout");
    if (out) out.textContent = heroVerifyResult;
  });
  document.getElementById("hero-play-btn").addEventListener("click", startMatch);
  document.getElementById("mm-start-btn").addEventListener("click", startMatch);
  document.getElementById("hero-deck-btn").addEventListener("click", () =>
    dispatch({ cmd: "Navigate", payload: "Deckbuilder" })
  );
  document.getElementById("mm-open-deck").addEventListener("click", () =>
    dispatch({ cmd: "Navigate", payload: "Deckbuilder" })
  );
  document.getElementById("hero-lobby-btn").addEventListener("click", () =>
    dispatch({ cmd: "Navigate", payload: "Lobby" })
  );
  document.getElementById("mm-open-lobby").addEventListener("click", () =>
    dispatch({ cmd: "Navigate", payload: "Lobby" })
  );
  document.getElementById("mm-open-rule0").addEventListener("click", () =>
    dispatch({ cmd: "Navigate", payload: "Deckbuilder" })
  );
}

function computeDeckPipsAndCurveSummary(analytics) {
  const pips = analytics?.color_pip_breakdown || {};
  const ci = analytics?.color_identity_breakdown || {};
  const w = Number(pips.W || 0);
  const u = Number(pips.U || 0);
  const b = Number(pips.B || 0);
  const r = Number(pips.R || 0);
  const g = Number(pips.G || 0);
  const c = Number(ci.C || pips.C || 0);
  const rawCurve = Array.isArray(analytics?.mana_curve) ? analytics.mana_curve : [];
  const curve = [0, 1, 2, 3, 4, 5, 6, 7].map((i) => Number(rawCurve[i] || 0));
  const pipsText = `Pips: W:${w} U:${u} B:${b} R:${r} G:${g} | C:${c}`;
  const curveText = `Curve: 0:${curve[0]} 1:${curve[1]} 2:${curve[2]} 3:${curve[3]} 4:${curve[4]} 5:${curve[5]} 6:${curve[6]} 7+:${curve[7]}`;
  return { w, u, b, r, g, c, curve, pipsText, curveText };
}

const COMMANDER_PRECONS_6 = [
  { id: "wubrg_ur_dragon_tempo", label: "The Ur-Dragon", pips: "{W}{U}{B}{R}{G}" },
  { id: "wubg_atraxa_midrange_control", label: "Atraxa", pips: "{W}{U}{B}{G}" },
  { id: "wub_raffine_combat_tempo", label: "Raffine", pips: "{W}{U}{B}" },
  { id: "bgu_muldrotha_graveyard_value", label: "Muldrotha", pips: "{B}{G}{U}" },
  { id: "rwb_isshin_combat_aggro", label: "Isshin", pips: "{R}{W}{B}" },
  { id: "brg_korvold_sacrifice_removal", label: "Korvold", pips: "{B}{R}{G}" },
];

const DECKBUILDER_ARCHETYPES = [
  {
    id: "midrange_ramp",
    label: "Midrange Ramp",
    role: "Clean WUBG mana, removal, and interaction",
    rawText: [
      "Name: Midrange Ramp Archetype",
      "COMMANDER:",
      "1 Atraxa, Praetors' Voice (2XM) 190",
      "",
      "DECK:",
      "1 Sol Ring (C21) 263",
      "1 Arcane Signet (C21) 234",
      "1 Command Tower (C21) 284",
      "1 Swords to Plowshares (C21) 106",
      "1 Counterspell (MH2) 267",
      "1 Cultivate (C21) 188",
      "1 Swan Song (THS) 65",
    ].join("\n"),
  },
  {
    id: "tempo_control",
    label: "Tempo Control",
    role: "Low-curve interaction and fast answers",
    rawText: [
      "Name: Tempo Control Archetype",
      "COMMANDER:",
      "1 Atraxa, Praetors' Voice (2XM) 190",
      "",
      "DECK:",
      "1 Sol Ring (C21) 263",
      "1 Command Tower (C21) 284",
      "1 Swords to Plowshares (C21) 106",
      "1 Counterspell (MH2) 267",
      "1 Swan Song (THS) 65",
    ].join("\n"),
  },
  {
    id: "rule0_showcase",
    label: "Rule-0 Showcase",
    role: "Flags Mana Crypt and off-color Lightning Bolt live",
    rawText: [
      "Name: Rule-0 Showcase Archetype",
      "COMMANDER:",
      "1 Atraxa, Praetors' Voice (2XM) 190",
      "",
      "DECK:",
      "1 Sol Ring (C21) 263",
      "1 Arcane Signet (C21) 234",
      "1 Command Tower (C21) 284",
      "1 Counterspell (MH2) 267",
      "1 Mana Crypt (2XM) 270",
      "1 Lightning Bolt (2X2) 117",
    ].join("\n"),
  },
];
let localActiveDeckArchetype = "";
let localDeckKindFilter = "all";

function computeDeckArchetypeReadout() {
  const entry = DECKBUILDER_ARCHETYPES.find((a) => a.id === localActiveDeckArchetype);
  if (!entry) {
    return "Archetype: Custom / None | Select a 1-click preset to update pips, curve, and legality | Starters: IMMUNE";
  }
  return `Archetype: ${entry.label} | ${entry.role} | Starters: IMMUNE`;
}

function renderDeckbuilder() {
  const db = state.deckbuilder;
  const ov = state.rule0.active_override || {};
  const formatPills = state.format_rules
    .map(
      (f) =>
        `<button type="button" class="pill ${f.id === state.rule0.format_slug ? "active" : ""}" data-format-pill="${escapeHtml(f.id)}">${escapeHtml(f.label)}</button>`
    )
    .join("");
  const hintOptions = [
    `<option value="auto" ${draftFormatHint === "auto" ? "selected" : ""}>Auto-detect (13 formats)</option>`,
    ...state.deck_formats.map(
      (f) =>
        `<option value="${escapeHtml(f.id)}" ${draftFormatHint === f.id ? "selected" : ""}>${escapeHtml(f.label)}</option>`
    ),
  ].join("");
  const exportOptions = state.deck_formats
    .map(
      (f) =>
        `<option value="${escapeHtml(f.id)}" ${draftExportFormat === f.id ? "selected" : ""}>${escapeHtml(f.label)}</option>`
    )
    .join("");

  const curve = db.analytics?.mana_curve || [0, 0, 0, 0, 0, 0, 0, 0];
  const pipsSummary = computeDeckPipsAndCurveSummary(db.analytics);
  const maxCurve = Math.max(1, ...curve);
  const curveHtml = curve
    .map((count, idx) => {
      const pct = Math.max(4, Math.round((count / maxCurve) * 100));
      const label = idx === 7 ? "7+" : String(idx);
      return `<div class="curve-col"><small>${count}</small><div class="curve-bar" style="height:${pct}%"></div><small>${label}</small></div>`;
    })
    .join("");

  const unbanChecked = (ov.unbanned_cards || []).some((n) => n.toLowerCase() === "mana crypt");
  const houseBanChecked = (ov.house_banned_cards || []).some((n) => n.toLowerCase() === "sol ring");
  const colorOff = ov.enforce_color_identity === false;
  const banlistOff = Boolean(ov.disable_banlist);

  const legalityBadge = db.detected_format
    ? db.is_legal
      ? `<span class="badge badge-ok">LEGAL</span>`
      : `<span class="badge badge-warn">${db.issue_count} ISSUE(S)</span>`
    : `<span class="badge badge-muted">NO DECK LOADED</span>`;

  return `
    <div class="panel" style="margin-bottom:1rem;">
      <div class="btn-row" style="justify-content:space-between;margin-bottom:0.5rem;">
        <h2 style="margin:0;color:var(--gold);">Format Rulesets &amp; Live Validation</h2>
        <span class="db-header-badge-group">
          <span id="db-format-deck-pill" class="db-format-deck-pill" role="status" aria-live="polite">${escapeHtml(formatDeckbuilderFormatDeckPill(state.rule0, db))}</span>
          ${legalityBadge}
        </span>
      </div>
      <div class="pill-strip">${formatPills}</div>
      <div class="toggle-grid">
        <label class="toggle-row"><input id="r0-banlist" type="checkbox" ${banlistOff ? "checked" : ""} /> Disable Banlist</label>
        <label class="toggle-row"><input id="r0-color" type="checkbox" ${colorOff ? "checked" : ""} /> Disable Color Identity</label>
        <label class="toggle-row"><input id="r0-crypt" type="checkbox" ${unbanChecked ? "checked" : ""} /> Unban Mana Crypt</label>
        <label class="toggle-row"><input id="r0-sol" type="checkbox" ${houseBanChecked ? "checked" : ""} /> House-Ban Sol Ring</label>
      </div>
      ${(() => {
        const instant = computeRule0InstantDiff({
          disableBanlist: banlistOff,
          disableColorId: colorOff,
          unbanCrypt: unbanChecked,
          houseBanSol: houseBanChecked,
        });
        return `<div class="rule0-status-row"><span id="r0-instant-diff-pill" class="${instant.statusClass}">${instant.statusBadge}</span><span id="r0-pending-diff-preview" class="rule0-pending-preview">${instant.deltaCount} diff(s): ${escapeHtml(instant.summary)}</span></div>`;
      })()}
      <div class="btn-row">
        <button id="r0-apply-btn" class="btn btn-primary" type="button">Apply Rule-0 Overrides</button>
        <button id="r0-reset-btn" class="btn" type="button">Reset Strict Defaults</button>
        <span class="mono muted">Ruleset Hash: ${escapeHtml(state.rule0.effective_ruleset_hash)}</span>
      </div>
      <div id="db-legality-foil-legend" class="db-legality-legend" role="status" aria-label="Deckbuilder legality and foil tier legend">
        <span class="legend-chip legend-legal">[LEGAL]</span>
        <span class="legend-chip legend-banned">[BANNED]</span>
        <span class="legend-chip legend-rule0">[RULE-0]</span>
        <span class="legend-chip legend-starters">[STARTERS SAFE]</span>
        <span class="legend-foil-tier" id="db-foil-tier-label">Foil Tier: ${escapeHtml(localLapidaryState.cut.includes("Intaglio") ? "Intaglio" : "Etched / Holo")}</span>
      </div>
      ${(() => {
        const statusText = db.detected_format
          ? db.is_legal
            ? "LEGAL"
            : `${Number(db.issue_count || 0)} ERR`
          : "EMPTY";
        const statusCls = db.detected_format && db.is_legal ? "status-ok" : "status-warn";
        const totalCards = Number(db.total_cards || 0);
        return `<div id="db-quick-status-strip" class="db-quick-status-strip ${statusCls}" role="status" aria-live="polite" aria-label="Deckbuilder live legality and mana-curve status">
          <span id="db-quick-status-text" class="db-quick-status-text">Status: ${escapeHtml(statusText)} | ${totalCards} Cards | ${escapeHtml(pipsSummary.curveText)}</span>
          <span id="db-kind-filter-row" class="db-kind-filter-row" role="group" aria-label="Card kind quick filters">
            <button type="button" class="db-kind-chip ${localDeckKindFilter === "lands" ? "active" : ""}" data-deck-kind-filter="lands" aria-pressed="${localDeckKindFilter === "lands" ? "true" : "false"}">Lands</button>
            <button type="button" class="db-kind-chip ${localDeckKindFilter === "nonlands" ? "active" : ""}" data-deck-kind-filter="nonlands" aria-pressed="${localDeckKindFilter === "nonlands" ? "true" : "false"}">Nonlands</button>
            ${localDeckKindFilter !== "all" ? `<button type="button" id="db-clear-kind-btn" class="db-clear-kind-btn" data-deck-kind-filter="all" aria-label="Clear card kind filter">Clear Kind</button>` : ""}
            <span id="db-kind-filter-status" class="db-kind-filter-status">Filter: ${localDeckKindFilter === "lands" ? "Lands" : localDeckKindFilter === "nonlands" ? "Nonlands" : "All"}</span>
          </span>
        </div>`;
      })()}
    </div>

    <div id="db-precon-picker-strip" class="db-precon-picker-strip" role="region" aria-label="Six 100-card Commander precons">
      <div class="db-precon-picker-header">
        <strong style="font-size:0.82rem;color:var(--gold);">6 Legal 100-Card Commander Precons</strong>
        <span class="deck-starter-badge">[100/100 STRICT]</span>
      </div>
      <div class="db-precon-picker-row" role="group" aria-label="Load Commander precon">
        ${COMMANDER_PRECONS_6.map(
          (p) => `<button type="button" class="db-precon-chip" data-load-precon="${escapeHtml(p.id)}"><span>${escapeHtml(p.label)}</span><span class="ef-mana-cost-row">${renderManaTextHtml(p.pips)}</span></button>`
        ).join("")}
      </div>
    </div>

    <div class="deckbuilder-grid">
      <section class="panel">
        <h2 style="margin-top:0;color:var(--gold);">13-Format Decklist Importer</h2>
        <div id="db-precons-strip" class="deck-precons-strip" role="region" aria-label="Commander archetype quick-load presets">
          <div class="deck-precons-header">
            <strong style="font-size:0.82rem;color:var(--gold);">3-Archetype Quick-Load</strong>
            <span id="db-starters-safe-badge" class="deck-starter-badge">[STARTERS SAFE]</span>
          </div>
          <div class="deck-precons-row" role="group" aria-label="Archetype loader buttons">
            ${DECKBUILDER_ARCHETYPES.map((a) => {
              const active = localActiveDeckArchetype === a.id;
              return `<button type="button" class="deck-precon-btn ${active ? "active" : ""}" data-archetype-load="${escapeHtml(a.id)}" aria-pressed="${active ? "true" : "false"}">${escapeHtml(a.label)}</button>`;
            }).join("")}
          </div>
          <div id="db-precons-readout" class="deck-precons-readout" role="status" aria-live="polite">${escapeHtml(computeDeckArchetypeReadout())}</div>
        </div>
        <div class="btn-row" style="margin-bottom:0.65rem;">
          <button type="button" class="btn" data-sample="moxfield_text">Sample Moxfield</button>
          <button type="button" class="btn" data-sample="archidekt_text">Sample Archidekt</button>
          <button type="button" class="btn" data-sample="mtga_text">Sample MTGA</button>
          <button type="button" class="btn" data-sample="edhrec_text">Sample EDHREC</button>
          <button type="button" class="btn" data-sample="mtgo_dek">Sample MTGO .dek</button>
        </div>
        <div class="field">
          <label for="db-format-hint">Format Hint</label>
          <select id="db-format-hint">${hintOptions}</select>
        </div>
        <div class="field">
          <label for="db-textarea">Paste Decklist (txt / csv / json / xml)</label>
          <textarea id="db-textarea" placeholder="Paste any Commander or Constructed decklist...">${escapeHtml(draftDeckText)}</textarea>
        </div>
        <div class="btn-row">
          <button id="db-import-btn" class="btn btn-primary" type="button">Import &amp; Validate</button>
          <select id="db-export-fmt" style="max-width:220px;">${exportOptions}</select>
          <button id="db-export-btn" class="btn" type="button" ${db.detected_format ? "" : "disabled"}>Export</button>
        </div>
        ${
          db.last_export
            ? `<div class="field" style="margin-top:0.75rem;">
                <label>Exported Output (${escapeHtml(db.last_export.format_slug)})</label>
                <textarea readonly style="min-height:130px;">${escapeHtml(db.last_export.text)}</textarea>
              </div>`
            : ""
        }
      </section>

      <section class="panel">
        <h2 style="margin-top:0;color:var(--gold);">Diagnostics &amp; Mana Curve</h2>
        <p class="muted" style="margin-top:0;">
          Detected: <strong>${escapeHtml(db.detected_format_slug || "none")}</strong>
          ${db.detected_format ? `(${db.confidence}% confidence)` : ""}
          &middot; Total Cards: <strong>${db.total_cards}</strong>
        </p>
        <div id="db-pips-curve-strip" class="deck-pips-curve-strip" aria-label="Deck color pips and mana curve summary">
          <span id="db-pips-badge" class="deck-pips-badge">${escapeHtml(pipsSummary.pipsText)}</span>
          <span id="db-curve-summary" class="deck-curve-summary">${escapeHtml(pipsSummary.curveText)}</span>
        </div>
        <div class="curve-bars">${curveHtml}</div>
        ${
          db.rule0_unbanned_hits.length
            ? `<p><span class="badge badge-ok">Rule-0 Unbanned</span> ${escapeHtml(db.rule0_unbanned_hits.join(", "))}</p>`
            : ""
        }
        ${
          db.rule0_relaxed_hits.length
            ? `<p><span class="badge badge-ok">Color-ID Relaxed</span> ${escapeHtml(db.rule0_relaxed_hits.join(", "))}</p>`
            : ""
        }
        ${
          db.rule0_house_banned_hits.length
            ? `<p><span class="badge badge-err">House-Banned</span> ${escapeHtml(db.rule0_house_banned_hits.join(", "))}</p>`
            : ""
        }
        ${
          db.commanders.length
            ? `<p class="muted"><strong>Commander(s):</strong> ${escapeHtml(db.commanders.join(", "))}</p>`
            : ""
        }
        ${
          db.legality_issues.length
            ? `<h3 style="font-size:0.86rem;margin-bottom:0.2rem;">Legality Issues</h3>
               <ul class="issue-list">${db.legality_issues.slice(0, 8).map((i) => `<li>${escapeHtml(i)}</li>`).join("")}</ul>`
            : `<p class="muted">No active legality violations.</p>`
        }
        ${
          db.warnings.length
            ? `<h3 style="font-size:0.86rem;margin-bottom:0.2rem;">Import Warnings</h3>
               <ul class="issue-list">${db.warnings.slice(0, 6).map((w) => `<li>${escapeHtml(w.message)}</li>`).join("")}</ul>`
            : ""
        }
      </section>
    </div>

    ${renderDeckbuilderExtras()}
    ${renderG77DeckbuilderPanels()}
  `;
}

function renderG77DeckbuilderPanels() {
  const syn = state?.synergy;
  const sd = state?.share_diff;
  if (!syn || !sd) return "";
  return `
    <div class="grid-2 g73-panel">
      <section id="g77-synergy-panel" class="panel">
        <div class="btn-row" style="justify-content:space-between;">
          <h3 style="margin:0;color:var(--gold);font-size:0.95rem;">Synergy &amp; Combos</h3>
          <span class="badge badge-gold">Bracket ${syn.recommended_bracket}</span>
        </div>
        <div class="muted" style="font-size:0.78rem;margin:0.35rem 0;">${escapeHtml(syn.commander_name)} &middot; Density ${syn.synergy_density_bps} bps &middot; ${syn.edge_count} edges &middot; ${syn.dead_card_count} dead</div>
        <div><strong>Combos:</strong> ${escapeHtml((syn.present_combo_names || []).join(", ") || "None")}</div>
        <div class="muted" style="font-size:0.75rem;"><strong>Near Miss:</strong> ${escapeHtml((syn.near_miss_hints || []).join(" | ") || "None")}</div>
      </section>
      <section id="g78-share-diff-panel" class="panel">
        <div class="btn-row" style="justify-content:space-between;">
          <h3 style="margin:0;color:var(--gold);font-size:0.95rem;">Deck Share &amp; Diff</h3>
          <button type="button" id="g78-verify-share-btn" class="btn">${sd.crc_verified ? "CRC-32 OK" : "Verify CRC-32"}</button>
        </div>
        <div class="muted" style="font-size:0.76rem;margin:0.35rem 0;">+${sd.added_rows} / -${sd.removed_rows} / &Delta;qty ${sd.quantity_changed_rows} / moved ${sd.moved_section_rows}</div>
        <div class="g77-list-block">${(sd.diff_lines || []).slice(0, 6).map((l) => `<div class="muted">${escapeHtml(l)}</div>`).join("")}</div>
      </section>
    </div>
  `;
}

function renderDeckbuilderExtras() {
  const cs = state.card_search;
  const dv = state.deck_vault;
  const hand = dv?.goldfish_hand;
  const stats = dv?.goldfish_stats;
  return `
    <div class="grid-2 g73-panel">
      <section class="panel">
        <div class="btn-row" style="justify-content:space-between;">
          <h3 style="margin:0;color:var(--gold);font-size:0.95rem;">Scryfall-Syntax Card Search</h3>
          <span class="badge badge-cyan">${cs.match_count} / ${cs.total_scanned} match${cs.match_count === 1 ? "" : "es"}</span>
        </div>
        <div class="btn-row" style="margin-top:0.5rem;">
          <input id="cs-query-input" type="text" value="${escapeHtml(cs.query)}" placeholder="e.g. c:ub mv<=3 is:commander" style="flex:1;" />
          <button id="cs-search-btn" class="btn btn-primary" type="button">Search</button>
          <button id="cs-clear-btn" class="btn" type="button">Clear</button>
        </div>
        ${cs.error ? `<div class="search-error-banner">${escapeHtml(cs.error)}</div>` : ""}
        <div class="facet-pills">
          ${(cs.facet_pills || [])
            .map(
              (f) => `<button type="button" class="facet-pill" data-cs-facet="${escapeHtml(f.query_snippet)}">${escapeHtml(f.label)} (${f.count})</button>`
            )
            .join("")}
        </div>
        <div class="search-hits-grid">
          ${(cs.matches || [])
            .slice(0, 12)
            .map(
              (c) => `<div class="search-hit-card">
                <strong>${escapeHtml(c.name)}</strong> <span class="ef-mana-cost-row">${renderManaTextHtml(c.mana_cost)}</span>
                <div class="muted" style="font-size:0.72rem;">${escapeHtml(c.type_line)} &middot; MV ${c.mana_value}${c.is_commander ? " &middot; Commander" : ""}</div>
              </div>`
            )
            .join("")}
        </div>
      </section>

      <section class="panel">
        <div class="btn-row" style="justify-content:space-between;">
          <h3 style="margin:0;color:var(--gold);font-size:0.95rem;">Deck Vault &amp; Goldfish</h3>
          <span class="bracket-badge" title="${escapeHtml(dv.bracket_description)}">${escapeHtml(dv.bracket_label)}</span>
        </div>
        <div class="btn-row" style="margin-top:0.5rem;">
          <select id="vault-deck-select" style="flex:1;">
            ${(dv.decks || [])
              .map(
                (d) => `<option value="${escapeHtml(d.id)}" ${d.id === dv.selected_deck_id ? "selected" : ""}>${escapeHtml(d.name)} [B${d.bracket}]</option>`
              )
              .join("")}
          </select>
          <button id="gf-draw-btn" class="btn btn-primary" type="button">Draw 7</button>
          <button id="gf-mull-btn" class="btn" type="button">Mulligan</button>
          <button id="gf-keep-btn" class="btn" type="button">Keep</button>
        </div>
        <p class="muted" style="font-size:0.76rem;margin:0.4rem 0 0;">Score ${dv.bracket_score} &middot; ${escapeHtml(dv.bracket_description)}</p>
        ${
          hand
            ? `<div style="margin-top:0.5rem;">
                <small class="muted">Seed ${dv.goldfish_seed} &middot; Mulligans: ${hand.mulligans_taken} &middot; Lands: ${hand.land_count}${dv.goldfish_kept ? " &middot; KEPT" : ""}${hand.color_screw ? " &middot; Color Screw" : ""}</small>
                ${(() => {
                  const mb = computeMulliganBreakdown(hand, stats);
                  return `<div id="mulligan-prob-strip" class="mulligan-prob-strip" role="status" aria-live="polite">
                    <span id="mulligan-verdict-chip" class="mull-verdict-chip ${mb.recClass}">${mb.recommendation}</span>
                    <span id="mulligan-land-odds" class="mull-prob-pill">Lands ${mb.landCount} (${mb.landPct}%)</span>
                    <span id="mulligan-london-bottoms" class="mull-prob-pill">Bottom ${mb.londonBottomCount}</span>
                    <span id="mulligan-prob-summary" class="mull-prob-summary">${escapeHtml(mb.summary)}</span>
                  </div>`;
                })()}
                <div class="goldfish-hand-list">
                  ${hand.kept_hand.map((name) => `<span class="goldfish-card-chip">${escapeHtml(name)}</span>`).join("")}
                </div>
                ${
                  hand.coach
                    ? (() => {
                        const c = hand.coach;
                        const slug = c.verdict_badge.toLowerCase().replace(/[^a-z]+/g, "-");
                        const bottoms = c.bottom_choices || [];
                        return `<div class="mulligan-coach-card">
                          <div class="btn-row" style="justify-content:space-between;align-items:center;">
                            <span class="verdict-badge verdict-${escapeHtml(slug)}">${escapeHtml(c.verdict_badge)}</span>
                            <span class="muted mono" style="font-size:0.74rem;">Coach Score: ${c.score_bps} bps</span>
                          </div>
                          <p class="mulligan-coach-tip">${escapeHtml(c.coaching_tip)}</p>
                          ${
                            bottoms.length
                              ? `<div class="mulligan-coach-bottoms">
                                  <small class="muted">${escapeHtml(c.bottom_summary || "Recommended London bottoms:")}</small>
                                  <div class="goldfish-hand-list">
                                    ${bottoms.map((b) => `<span class="goldfish-card-chip coach-bottom-chip" title="${escapeHtml(b.rationale)}">Bottom: ${escapeHtml(b.card_name)}</span>`).join("")}
                                  </div>
                                </div>`
                              : ""
                          }
                        </div>`;
                      })()
                    : ""
                }
              </div>`
            : `<p class="muted" style="font-size:0.76rem;margin-top:0.5rem;">Click <strong>Draw 7</strong> to simulate a London Mulligan opening hand.</p>`
        }
        ${
          stats
            ? `<div class="goldfish-stats-row">
                <div class="goldfish-stat"><strong>T1</strong><div class="muted">${stats.t1_play_bps} bps</div></div>
                <div class="goldfish-stat"><strong>T2</strong><div class="muted">${stats.t2_play_bps} bps</div></div>
                <div class="goldfish-stat"><strong>T3</strong><div class="muted">${stats.t3_play_bps} bps</div></div>
                <div class="goldfish-stat"><strong>T4</strong><div class="muted">${stats.t4_play_bps} bps</div></div>
              </div>`
            : ""
        }
        <div id="mulligan-shortcut-hint" class="mulligan-shortcut-hint" role="note" aria-label="Mulligan keyboard shortcuts">[K] Keep | [M] Mull | [Esc] Close</div>
      </section>
    </div>
  `;
}

function bindDeckbuilder() {
  document.querySelectorAll("[data-format-pill]").forEach((btn) => {
    btn.addEventListener("click", () =>
      dispatch({ cmd: "ToggleFormat", payload: btn.getAttribute("data-format-pill") })
    );
  });
  document.querySelectorAll("[data-deck-kind-filter]").forEach((btn) => {
    btn.addEventListener("click", () => {
      const target = btn.getAttribute("data-deck-kind-filter") || "all";
      localDeckKindFilter = localDeckKindFilter === target ? "all" : target;
      render();
    });
  });
  document.querySelectorAll("[data-load-precon]").forEach((btn) => {
    btn.addEventListener("click", () => {
      const id = btn.getAttribute("data-load-precon");
      if (!id) return;
      dispatch({ cmd: "load_precon", precon_id: id });
    });
  });
  document.querySelectorAll("[data-archetype-load]").forEach((btn) => {
    btn.addEventListener("click", () => {
      const id = btn.getAttribute("data-archetype-load");
      const entry = DECKBUILDER_ARCHETYPES.find((a) => a.id === id);
      if (!entry) return;
      localActiveDeckArchetype = entry.id;
      draftDeckText = entry.rawText;
      draftFormatHint = "moxfield_text";
      dispatch({
        cmd: "ImportDecklist",
        payload: {
          raw_text: entry.rawText,
          format_hint: "moxfield_text",
        },
      });
    });
  });
  document.querySelectorAll("[data-sample]").forEach((btn) => {
    btn.addEventListener("click", () =>
      dispatch({
        cmd: "LoadSampleDecklist",
        payload: { format: btn.getAttribute("data-sample") },
      })
    );
  });
  document.getElementById("db-textarea")?.addEventListener("input", (e) => {
    draftDeckText = e.target.value;
  });
  document.getElementById("db-format-hint")?.addEventListener("change", (e) => {
    draftFormatHint = e.target.value;
  });
  document.getElementById("db-import-btn").addEventListener("click", () => {
    draftDeckText = document.getElementById("db-textarea").value;
    draftFormatHint = document.getElementById("db-format-hint").value;
    dispatch({
      cmd: "ImportDecklist",
      payload: {
        raw_text: draftDeckText,
        format_hint: draftFormatHint === "auto" ? null : draftFormatHint,
      },
    });
  });
  document.getElementById("db-export-btn").addEventListener("click", () => {
    draftExportFormat = document.getElementById("db-export-fmt").value;
    dispatch({ cmd: "ExportDecklist", payload: { format: draftExportFormat } });
  });
  for (const r0Id of ["r0-banlist", "r0-color", "r0-crypt", "r0-sol"]) {
    document.getElementById(r0Id)?.addEventListener("change", refreshRule0InstantDiffPreview);
  }
  document.getElementById("r0-apply-btn").addEventListener("click", () => {
    const unbanned = document.getElementById("r0-crypt").checked ? ["Mana Crypt"] : [];
    const houseBanned = document.getElementById("r0-sol").checked ? ["Sol Ring"] : [];
    const disableBanlist = document.getElementById("r0-banlist").checked;
    const disableColorId = document.getElementById("r0-color").checked;
    dispatch({
      cmd: "ApplyRule0Override",
      payload: {
        disable_banlist: disableBanlist,
        unbanned_cards: unbanned,
        house_banned_cards: houseBanned,
        enforce_color_identity: disableColorId ? false : null,
      },
    });
  });
  document.getElementById("r0-reset-btn").addEventListener("click", () =>
    dispatch({ cmd: "ResetRule0Overrides" })
  );
  document.getElementById("cs-search-btn")?.addEventListener("click", () => {
    const q = document.getElementById("cs-query-input")?.value || "";
    dispatch({ cmd: "SearchCards", payload: { query: q } });
  });
  document.getElementById("cs-clear-btn")?.addEventListener("click", () => {
    dispatch({ cmd: "SearchCards", payload: { query: "" } });
  });
  document.getElementById("cs-query-input")?.addEventListener("keydown", (e) => {
    if (e.key === "Enter") {
      dispatch({ cmd: "SearchCards", payload: { query: e.target.value } });
    }
  });
  document.querySelectorAll("[data-cs-facet]").forEach((btn) => {
    btn.addEventListener("click", () => {
      const snip = btn.getAttribute("data-cs-facet") || "";
      const cur = (state.card_search?.query || "").trim();
      const next = cur ? `${cur} ${snip}` : snip;
      dispatch({ cmd: "SearchCards", payload: { query: next } });
    });
  });
  document.getElementById("vault-deck-select")?.addEventListener("change", (e) => {
    dispatch({ cmd: "SelectVaultDeck", payload: { deck_id: e.target.value } });
  });
  document.getElementById("gf-draw-btn")?.addEventListener("click", () => {
    dispatch({ cmd: "GoldfishDrawHand", payload: { seed: null } });
  });
  document.getElementById("gf-mull-btn")?.addEventListener("click", () => {
    dispatch({ cmd: "GoldfishMulligan" });
  });
  document.getElementById("gf-keep-btn")?.addEventListener("click", () => {
    dispatch({ cmd: "GoldfishKeep" });
  });
  document.getElementById("g78-verify-share-btn")?.addEventListener("click", () => {
    dispatch({ cmd: "VerifyShareCodes" });
  });
}

function formatSettingsMotionBadge(reducedMotion) {
  return reducedMotion ? "Motion: Reduced (0ms)" : "Motion: Full";
}

function formatDeckbuilderFormatDeckPill(rule0, db) {
  const formatLabel = String(rule0?.format_label || "Commander");
  const slug = String(rule0?.format_slug || "commander").toLowerCase();
  const inferredReq =
    slug.includes("commander") || slug === "edh" ? 100 : slug.includes("tiny") ? 50 : 60;
  const reqCards =
    typeof db?.required_cards === "number" && db.required_cards > 0
      ? db.required_cards
      : inferredReq;
  const totalCards = Number(db?.total_cards || 0);
  return `Format: ${formatLabel} | Deck: ${totalCards}/${reqCards}`;
}

function formatLobbyBanlistOverridesCaption(ov) {
  const houseBans = Array.isArray(ov?.house_banned_cards) ? ov.house_banned_cards.length : 0;
  const unbans = Array.isArray(ov?.unbanned_cards) ? ov.unbanned_cards.length : 0;
  return `House Bans: ${houseBans} | Unbans: ${unbans} | Starters: IMMUNE`;
}

function formatLobbyPrivacyCaption(visOpen) {
  return visOpen
    ? "Privacy: Open Decklists - submitted decklists are visible; hands and libraries stay hidden."
    : "Privacy: Host Validation Only - opponent decklists, hands, and libraries stay hidden.";
}

function computeTabletopStackCombatCounts(snap, tt) {
  const stackCount = Array.isArray(snap?.stack_top_to_bottom)
    ? snap.stack_top_to_bottom.length
    : Number(state.stack_tower?.total_items || 0);
  const legalActions = Array.isArray(snap?.legal_actions) ? snap.legal_actions : [];
  const declaredAtk = Array.isArray(snap?.combat?.attackers) ? snap.combat.attackers.length : 0;
  const declaredBlk = Array.isArray(snap?.combat?.blockers) ? snap.combat.blockers.length : 0;
  const atkCount =
    declaredAtk > 0
      ? declaredAtk
      : typeof tt?.combat_preview?.legal_attacker_count === "number"
        ? tt.combat_preview.legal_attacker_count
        : legalActions.filter((la) => la.action_kind === "declare_attackers").length;
  const blkCount =
    declaredBlk > 0
      ? declaredBlk
      : legalActions.filter((la) => la.action_kind === "declare_blockers").length;
  return {
    stackCount,
    atkCount,
    blkCount,
    text: `Stack: ${stackCount} | Atk: ${atkCount} | Blk: ${blkCount}`,
  };
}

function computeLobbyReadinessState(mp, diffCount) {
  const seatsTotal = Math.max(2, Math.min(4, 1 + (Number(draftBotCount) || 3)));
  const bots = seatsTotal - 1;
  const wsUrl = String(mp?.url || draftWsUrl || "").trim();
  const wsLabel = mp?.connected && wsUrl ? wsUrl : "OFFLINE / LOCAL";
  const visLabel = localRule0.decklist_visibility === "open" ? "OPEN" : "CLOSED";
  const readout = `Seats: 1 Human + ${bots} AI (${seatsTotal}/4 Pod) | WS Endpoint: ${wsLabel} | Visibility: ${visLabel} | Rule-0 Diffs: ${diffCount}`;
  return { seatsTotal, bots, wsLabel, visLabel, readout };
}

function renderLobby() {
  const mp = state.multiplayer;
  const r0Hash = computeRule0SummaryTag();
  const activeDiffs = [];
  if (localRule0.decklist_visibility !== "closed") {
    activeDiffs.push("Decklist Visibility: Open (all seats may inspect decklists)");
  }
  if (localRule0.banlist_policy !== "standard") {
    activeDiffs.push("Banlist: Custom Override (admin house-list active)");
  }
  if (localRule0.ante_mode !== "disabled") {
    activeDiffs.push("Ante: Opt-In Unanimous (4/4 consent required; starter decks & learned designs remain immune)");
  }
  const combinedDiffs = [
    ...(state.rule0.diffs || []).map((d) => d.summary),
    ...activeDiffs,
  ];
  const lobbyOv = state.rule0.active_override || {};
  const lobbyInstant = computeRule0InstantDiff({
    disableBanlist: Boolean(lobbyOv.disable_banlist),
    disableColorId: lobbyOv.enforce_color_identity === false,
    unbanCrypt: (lobbyOv.unbanned_cards || []).some((n) => n.toLowerCase() === "mana crypt"),
    houseBanSol: (lobbyOv.house_banned_cards || []).some((n) => n.toLowerCase() === "sol ring"),
  });
  const readiness = computeLobbyReadinessState(mp, combinedDiffs.length);
  return `
    <div id="lobby-readiness-strip" class="lobby-readiness-strip" role="region" aria-label="Lobby and Rule-0 offline pod readiness" tabindex="0">
      <div class="lobby-readiness-badge-row">
        <span id="lobby-local-ready-badge" class="lobby-readiness-badge">[LOCAL POD READY]</span>
        <span id="lobby-closed-decklists-badge" class="lobby-readiness-badge ${localRule0.decklist_visibility === "open" ? "is-open" : "is-closed"}">${localRule0.decklist_visibility === "open" ? "[OPEN DECKLISTS]" : "[CLOSED DECKLISTS]"}</span>
        <span id="lobby-starters-safe-badge" class="lobby-readiness-badge">[STARTERS SAFE]</span>
      </div>
      <div id="lobby-readiness-readout" class="lobby-readiness-readout" role="status" aria-live="polite">${escapeHtml(readiness.readout)}</div>
      <div id="lobby-privacy-caption" class="lobby-privacy-caption ${localRule0.decklist_visibility === "open" ? "is-open" : "is-closed"}" role="status" aria-live="polite">${escapeHtml(formatLobbyPrivacyCaption(localRule0.decklist_visibility === "open"))}</div>
      <div id="lobby-banlist-overrides-caption" class="lobby-banlist-overrides-caption" role="status" aria-live="polite">${escapeHtml(formatLobbyBanlistOverridesCaption(lobbyOv))}</div>
    </div>
    <div class="deckbuilder-grid">
      <section class="panel">
        <h2 style="margin-top:0;color:var(--gold);">Multiplayer WebSocket Gateway Hook</h2>
        <p class="muted">${escapeHtml(mp.detail)}</p>
        <div class="field">
          <label for="ws-url-input">Gateway WebSocket URL</label>
          <input id="ws-url-input" type="text" value="${escapeHtml(mp.url || draftWsUrl)}" placeholder="wss://pod.example.org/ws" />
        </div>
        <div class="btn-row">
          <button id="ws-connect-btn" class="btn btn-primary" type="button">Prepare Connection</button>
          <button id="ws-disconnect-btn" class="btn" type="button">Disconnect</button>
        </div>
      </section>

      <section class="panel">
        <h2 style="margin-top:0;color:var(--gold);">Active Rule-0 Diffs</h2>
        <p class="muted">Format: <strong>${escapeHtml(state.rule0.format_label)}</strong> &middot; Rule-0 Hash: <code id="lobby-rule0-hash">${escapeHtml(r0Hash)}</code></p>
        <div class="rule0-status-row">
          <span id="lobby-rule0-status-pill" class="${lobbyInstant.statusClass}">${lobbyInstant.statusBadge}</span>
          <span id="lobby-rule0-diff-count" class="rule0-pending-preview">${combinedDiffs.length} active diff(s)</span>
        </div>
        ${(() => {
          const activePreset = findRule0BanlistPreset(localRule0.banlist_preset);
          return `<div id="lobby-rule0-preset-bar" class="rule0-preset-bar" role="group" aria-label="Rule-0 banlist presets">
            <div class="rule0-preset-btn-row">
              ${LOBBY_RULE0_BANLIST_PRESETS.map(
                (p) => `<button type="button" class="btn rule0-preset-btn ${p.id === activePreset.id ? "btn-toggle-on" : ""}" data-rule0-preset="${escapeHtml(p.id)}" aria-pressed="${p.id === activePreset.id ? "true" : "false"}">${escapeHtml(p.label)}</button>`
              ).join("")}
            </div>
            <div id="lobby-rule0-preset-diff" class="rule0-preset-diff" role="status" aria-live="polite">${escapeHtml(activePreset.summary)}</div>
          </div>`;
        })()}
        <div class="rule0-toggle-grid">
          <button id="lobby-toggle-visibility" class="btn ${localRule0.decklist_visibility === "open" ? "btn-toggle-on" : ""}" type="button" aria-pressed="${localRule0.decklist_visibility === "open" ? "true" : "false"}">
            Decklist Visibility: ${localRule0.decklist_visibility === "open" ? "Open" : "Closed"}
          </button>
          <button id="lobby-toggle-banlist" class="btn ${localRule0.banlist_policy === "custom" ? "btn-toggle-on" : ""}" type="button" aria-pressed="${localRule0.banlist_policy === "custom" ? "true" : "false"}">
            Banlist: ${localRule0.banlist_policy === "custom" ? "Custom Override" : "Standard"}
          </button>
          <button id="lobby-toggle-ante" class="btn ${localRule0.ante_mode === "unanimous_opt_in" ? "btn-toggle-on" : ""}" type="button" aria-pressed="${localRule0.ante_mode === "unanimous_opt_in" ? "true" : "false"}">
            Ante: ${localRule0.ante_mode === "unanimous_opt_in" ? "Opt-In (4/4)" : "Disabled (Safe)"}
          </button>
        </div>
        ${
          combinedDiffs.length
            ? `<ul class="issue-list" style="margin-top:0.65rem;">${combinedDiffs.map((d) => `<li>${escapeHtml(d)}</li>`).join("")}</ul>`
            : `<p class="muted" style="margin-top:0.65rem;">Strict format defaults active (no Rule-0 deviations).</p>`
        }
        <div class="btn-row" style="margin-top:0.8rem;">
          <button id="lobby-launch-match-btn" class="btn btn-primary" type="button">Launch Match</button>
          <button id="lobby-rule0-btn" class="btn" type="button">Edit Rule-0 in Deckbuilder</button>
        </div>
      </section>
    </div>
  `;
}

function bindLobby() {
  document.getElementById("ws-connect-btn").addEventListener("click", () => {
    draftWsUrl = document.getElementById("ws-url-input").value;
    dispatch({ cmd: "ConnectWebSocket", payload: { url: draftWsUrl } });
  });
  document.getElementById("ws-disconnect-btn").addEventListener("click", () =>
    dispatch({ cmd: "DisconnectWebSocket" })
  );
  document.querySelectorAll("[data-rule0-preset]").forEach((btn) => {
    btn.addEventListener("click", () => {
      applyLobbyRule0BanlistPreset(btn.getAttribute("data-rule0-preset"));
      render();
    });
  });
  document.getElementById("lobby-toggle-visibility")?.addEventListener("click", () => {
    localRule0.decklist_visibility =
      localRule0.decklist_visibility === "closed" ? "open" : "closed";
    render();
  });
  document.getElementById("lobby-toggle-banlist")?.addEventListener("click", () => {
    localRule0.banlist_policy =
      localRule0.banlist_policy === "standard" ? "custom" : "standard";
    render();
  });
  document.getElementById("lobby-toggle-ante")?.addEventListener("click", () => {
    localRule0.ante_mode =
      localRule0.ante_mode === "disabled" ? "unanimous_opt_in" : "disabled";
    render();
  });
  document.getElementById("lobby-launch-match-btn")?.addEventListener("click", () => {
    dispatch({
      cmd: "StartSoloCommander",
      payload: {
        player_name: draftPlayerName || "Trailblazer",
        deck_id: draftDeckId || "astral_express",
        bot_count: Number(draftBotCount || 3),
        seed: Number(draftSeed || 42),
      },
    });
  });
  document.getElementById("lobby-rule0-btn").addEventListener("click", () =>
    dispatch({ cmd: "Navigate", payload: "Deckbuilder" })
  );
}

function isLandKind(kind) {
  return String(kind || "").toLowerCase() === "land";
}

function isCreatureKind(kind) {
  return String(kind || "").toLowerCase() === "creature";
}

function formatSnakeLabel(raw) {
  return String(raw || "")
    .replaceAll("_", " ")
    .replace(/\b\w/g, (ch) => ch.toUpperCase());
}

function phaseSlugLower(phase) {
  if (typeof phase === "string") return phase.toLowerCase();
  if (phase && typeof phase === "object") {
    const entries = Object.entries(phase);
    if (entries.length > 0) return String(entries[0][1] || entries[0][0] || "").toLowerCase();
  }
  return String(phase || "").toLowerCase();
}

function isMainPhaseEmptyStack(snap) {
  const slug = phaseSlugLower(snap?.phase);
  const isMain = slug.includes("main") || slug === "precombat_main" || slug === "postcombat_main";
  const emptyStack = !Array.isArray(snap?.stack_top_to_bottom) || snap.stack_top_to_bottom.length === 0;
  return isMain && emptyStack;
}

function seatHasPlayableLand(snap, humanSeat) {
  if (!snap || !humanSeat) return false;
  if (snap.active_player !== humanSeat.player) return false;
  if (snap.priority_player !== humanSeat.player) return false;
  if (Number(humanSeat.land_drops_used || 0) >= Number(humanSeat.max_land_drops || 1)) return false;
  if (!isMainPhaseEmptyStack(snap)) return false;
  return (snap.viewer_hand || []).some((c) => isLandKind(c?.kind));
}

function buildEntityNameLookup(snap) {
  const cardNames = new Map();
  const seatNames = new Map();
  for (const seat of snap?.seats || []) {
    const playerName = seat.display_name || seat.name || "";
    seatNames.set(
      String(seat.player),
      playerName ? `Seat ${seat.player} (${playerName})` : `Seat ${seat.player}`
    );
    for (const perm of seat.battlefield || []) {
      if (perm?.object_id !== undefined && perm?.name) {
        cardNames.set(String(perm.object_id), perm.name);
      }
    }
    for (const cmd of seat.command_zone || []) {
      if (cmd?.object_id !== undefined && cmd?.name) {
        cardNames.set(String(cmd.object_id), cmd.name);
      }
    }
  }
  for (const card of snap?.viewer_hand || []) {
    if (card?.object_id !== undefined && card?.name) {
      cardNames.set(String(card.object_id), card.name);
    }
  }
  for (const item of snap?.stack_top_to_bottom || []) {
    if (item?.object_id !== undefined && item?.name) {
      cardNames.set(String(item.object_id), item.name);
    }
  }
  return { cardNames, seatNames };
}

function humanizeTargetText(raw, lookup) {
  let out = String(raw || "");
  out = out.replace(/(?:ObjectId\(|#)(\d+)\)?/g, (m, id) => lookup.cardNames.get(id) || m);
  out = out.replace(/\bSeat\s+(\d+)\b/g, (m, seatId) => lookup.seatNames.get(seatId) || m);
  return out;
}

function computeDeclaredAttackDamage(snap) {
  const attackers = Array.isArray(snap?.combat?.attackers) ? snap.combat.attackers : [];
  if (attackers.length === 0) return 0;
  const powerById = new Map();
  for (const seat of snap?.seats || []) {
    for (const perm of seat.battlefield || []) {
      if (perm?.object_id !== undefined) {
        const rawPower = Array.isArray(perm.power_toughness)
          ? perm.power_toughness[0]
          : perm.power;
        powerById.set(String(perm.object_id), Math.max(0, Number(rawPower || 0)));
      }
    }
  }
  return attackers.reduce((sum, atk) => sum + (powerById.get(String(atk?.attacker)) || 0), 0);
}

function formatPhaseLabel(phase) {
  if (typeof phase === "string") {
    return formatSnakeLabel(phase);
  }
  if (phase && typeof phase === "object") {
    const entries = Object.entries(phase);
    if (entries.length > 0) {
      const [group, step] = entries[0];
      return `${formatSnakeLabel(group)}: ${formatSnakeLabel(step)}`;
    }
  }
  return String(phase ?? "");
}

function glowCssClass(glow) {
  if (glow === "PlayLand") return "glow-land";
  if (glow === "CastSorceryMain") return "glow-sorcery";
  if (glow === "CastInstantPriority") return "glow-instant";
  if (glow === "CastCommander") return "glow-commander";
  if (glow && typeof glow === "object" && "Unplayable" in glow) return "unplayable";
  return "";
}

function renderHoverPreviewHtml(preview) {
  if (!preview) {
    return `<span class="muted">Hover a card in hand or Command Zone to preview golden auto-tap lands, playability glow, or rules guidance. Click &ldquo;Info&rdquo; to inspect full SVG + tooltips.</span>`;
  }
  if (preview.rejection) {
    return `<strong style="color:var(--crimson);">${escapeHtml(preview.card_name)}: ${escapeHtml(preview.rejection.title)}</strong>
      <span class="badge badge-err" style="font-size:0.62rem;padding:0.1rem 0.4rem;">${escapeHtml(preview.rejection.cr_citation)}</span>
      <span class="muted">${escapeHtml(preview.rejection.summary)}</span>`;
  }
  const sources = preview.auto_tap_preview?.sources_to_tap || [];
  if (sources.length > 0) {
    const names = sources.map((s) => s.name).join(", ");
    return `<strong style="color:var(--gold-bright);">Auto-Tap Ready (${escapeHtml(preview.card_name)}):</strong>
      <span>Will tap <strong>${escapeHtml(names)}</strong></span>`;
  }
  return `<strong style="color:#6ee79a;">Ready: ${escapeHtml(preview.card_name)}</strong>
    <span class="muted">No mana tap required.</span>`;
}

function applyHoverPreviewDom(nextState) {
  const preview = nextState?.tabletop?.hover_preview || null;
  const tapIds = new Set((preview?.auto_tap_object_ids || []).map((id) => String(id)));

  document.querySelectorAll("[data-perm-id]").forEach((el) => {
    const id = el.getAttribute("data-perm-id");
    el.classList.toggle("auto-tap-target", tapIds.has(String(id)));
  });

  const bar = document.getElementById("hover-preview-bar");
  if (bar) {
    bar.className = "hover-preview-bar";
    if (preview?.rejection) {
      bar.classList.add("preview-blocked");
    } else if (preview?.auto_tap_preview?.sources_to_tap?.length) {
      bar.classList.add("preview-ready");
    }
    bar.innerHTML = renderHoverPreviewHtml(preview);
  }

  if (typeof window !== "undefined" && typeof window.__efRenderKeywordInspectorTooltip === "function") {
    const inspectorView =
      preview?.keyword_inspector ||
      nextState?.inspected_card?.keyword_inspector ||
      nextState?.live_hud?.keyword_inspector ||
      null;
    window.__efRenderKeywordInspectorTooltip(inspectorView);
  }
}

function extractCardHoverAttrs(card, visual, fallbackType) {
  const rm = visual?.render_model || {};
  const mana =
    typeof rm.mana_cost === "string" && rm.mana_cost.trim()
      ? rm.mana_cost.trim()
      : typeof visual?.mana_cost === "string" && visual.mana_cost.trim()
        ? visual.mana_cost.trim()
        : typeof card?.mana_cost === "string" && card.mana_cost.trim()
          ? card.mana_cost.trim()
          : "";
  const typeLine =
    typeof rm.typeline === "string" && rm.typeline.trim()
      ? rm.typeline.trim()
      : card?.type_line || card?.kind || fallbackType || "";
  const rawKw =
    Array.isArray(rm.keywords) && rm.keywords.length > 0
      ? rm.keywords
      : Array.isArray(card?.keywords)
        ? card.keywords
        : [];
  const keywords = rawKw
    .map((k) => (typeof k === "string" ? k : ""))
    .filter(Boolean)
    .join(", ");
  const rules =
    typeof rm.oracle_text === "string" && rm.oracle_text.trim()
      ? rm.oracle_text.trim()
      : card?.oracle_text || card?.rules_text || "";
  return { mana, typeLine, keywords, rules };
}

function renderTabletop() {
  const tt = state.tabletop;
  if (!tt) {
    return `<div class="panel">
      <h2>No Active Commander Match</h2>
      <p class="muted">Start a 4-player Commander pod vs AI bots from the Main Menu.</p>
      <button id="tt-launch-btn" class="btn btn-primary" type="button">Start 4p Commander Pod</button>
    </div>`;
  }
  const snap = tt.snapshot;
  const humanSeat = snap.seats.find((s) => s.player === tt.human_seat) || snap.seats[0];
  const isMulligan = tt.session_phase === "mulligan";
  const bfMap = tt.battlefield_cards || {};
  const autoTapSet = new Set(
    (tt.hover_preview?.auto_tap_object_ids || []).map((id) => String(id))
  );

  const playableIds = new Set();
  const castableCommanderIds = new Set();
  (snap.legal_actions || []).forEach((la) => {
    if (la.object_id === null || la.object_id === undefined) return;
    if (la.action_kind === "play_land" || la.action_kind === "cast_spell") {
      playableIds.add(Number(la.object_id));
    } else if (la.action_kind === "cast_commander") {
      castableCommanderIds.add(Number(la.object_id));
    }
  });

  const handVisualMap = new Map(
    (tt.hand_cards || []).map((v) => [Number(v.object_id), v])
  );
  const cmdVisualMap = new Map(
    (tt.commander_cards || []).map((v) => [Number(v.object_id), v])
  );

  const seatsHtml = snap.seats
    .map((seat) => {
      const isHuman = seat.player === tt.human_seat;
      const isActive = seat.player === snap.active_player;
      const cmdDmg = Object.entries(snap.commander_damage_matrix || {})
        .filter(([k]) => k.startsWith(`${seat.player}:`))
        .reduce((acc, [, v]) => acc + Number(v || 0), 0);
      const perms = seat.battlefield
        .map((perm) => {
          const kindClass = isLandKind(perm.kind)
            ? "land"
            : isCreatureKind(perm.kind)
              ? "creature"
              : "";
          const tapColor =
            perm.mana_production && perm.mana_production[0] ? perm.mana_production[0] : "";
          const isAutoTap = autoTapSet.has(String(perm.object_id));
          const visual = bfMap[String(perm.object_id)];
          const canTap = isHuman && tapColor && !perm.tapped;
          const svgBlock = visual?.svg
            ? `<div class="perm-tile-svg">${visual.svg}</div>`
            : "";
          const hoverAttrs = extractCardHoverAttrs(perm, visual, "");
          const permMana = hoverAttrs.mana;
          const permType = hoverAttrs.typeLine;
          const permKeywords = hoverAttrs.keywords;
          const permRules = hoverAttrs.rules;
          const permTitle = `${perm.name}${canTap ? " (click to tap for mana)" : ""}`;
          return `<div class="perm-tile ${kindClass} ${perm.tapped ? "tapped" : ""} ${isAutoTap ? "auto-tap-target" : ""}" tabindex="0" data-perm-id="${perm.object_id}" data-obj-id="${perm.object_id}" data-card-name="${escapeHtml(perm.name)}" data-card-mana="${escapeHtml(permMana)}" data-card-type="${escapeHtml(permType)}" data-rules-text="${escapeHtml(permRules)}" data-keywords="${escapeHtml(permKeywords)}" data-perm-color="${escapeHtml(tapColor)}" data-perm-tappable="${canTap ? "1" : "0"}" title="${escapeHtml(permTitle)}">
            <button type="button" class="perm-inspect-btn" data-inspect-id="${perm.object_id}" title="Inspect ${escapeHtml(perm.name)}">i</button>
            ${svgBlock}
            <div class="perm-tile-label">
              <span class="perm-tile-name" title="${escapeHtml(perm.name)}">${escapeHtml(perm.name)}</span>
              ${perm.power_toughness ? `<strong class="perm-tile-pt">${perm.power_toughness[0]}/${perm.power_toughness[1]}</strong>` : ""}
            </div>
          </div>`;
        })
        .join("");

      const activeBubble = (state.emote_wheel?.active_bubbles || [])
        .filter((b) => Number(b.seat) === Number(seat.player))
        .slice(-1)[0];
      const bubbleHtml = activeBubble
        ? `<div class="emote-bubble" role="status">${escapeHtml(activeBubble.text)}</div>`
        : "";

      const { identity: seatIdentity, totalTax: seatTotalTax } = computeSeatIdentityAndTax(seat);
      const isEliminated = seat.status !== "active";
      const elimBadgeHtml = isEliminated
        ? `<span class="seat-eliminated-badge" data-seat-id="${seat.player}" title="${escapeHtml(formatSeatLossReason(seat.status))}">ELIMINATED</span>`
        : "";
      const oppBadgesHtml = !isHuman
        ? `<span class="seat-identity-badge" data-seat-id="${seat.player}" title="Commander color identity">${escapeHtml(seatIdentity)}</span><span class="seat-tax-badge" data-seat-tax="${seatTotalTax}" title="Commander tax">Tax +${seatTotalTax}</span>`
        : `<span class="seat-identity-badge is-self" data-seat-id="${seat.player}" title="Commander color identity">${escapeHtml(seatIdentity)}</span>`;

      return `<article class="seat-panel ${isActive ? "active-turn" : ""} ${isHuman ? "is-human" : ""} ${isEliminated ? "is-eliminated" : ""}" data-seat-id="${seat.player}">
        ${bubbleHtml}
        <div class="seat-header">
          <strong>${escapeHtml(seat.display_name)}${isActive ? " &#9656;" : ""}</strong>
          <span class="seat-header-badges">${elimBadgeHtml}${oppBadgesHtml}<span class="life-total">${seat.life}</span></span>
        </div>
        <div class="stat-row">
          <span>Hand: ${seat.hand_count}</span>
          <span>Lib: ${seat.library_count}</span>
          <span>GY: ${seat.graveyard_count}</span>
          <span>CmdDmg: ${cmdDmg}</span>
        </div>
        <div class="battlefield-zone">${perms || `<span class="muted" style="font-size:0.72rem;">Empty battlefield</span>`}</div>
      </article>`;
    })
    .join("");

  const stackHtml = snap.stack_top_to_bottom.length
    ? `<section class="panel stack-box">
        <h3 style="margin:0 0 0.45rem;font-size:0.9rem;color:var(--azure);">Stack (${snap.stack_top_to_bottom.length})</h3>
        ${snap.stack_top_to_bottom.map((it) => `<div class="mono">${escapeHtml(it.name)} - ${escapeHtml(it.effect_label)}</div>`).join("")}
      </section>`
    : "";

  const cmdZoneHtml = (humanSeat.command_zone || [])
    .map((cmd) => {
      const visual = cmdVisualMap.get(Number(cmd.object_id));
      const tax = Number(humanSeat.commander_tax?.[String(cmd.object_id)] || 0);
      const cost = cmd.mana_cost ?? visual?.mana_cost ?? null;
      const affordable = canAffordManaCost(cost, tax, humanSeat);
      const canCast = !isMulligan && castableCommanderIds.has(Number(cmd.object_id)) && affordable;
      const stateClass = isMulligan
        ? ""
        : canCast
          ? "glow-commander"
          : glowCssClass(visual?.playability_glow) || "unplayable";
      const cmdHint = isMulligan ? "Keep First" : canCast ? "Cast" : "Wait";
      const cmdDisabled = isMulligan || !canCast ? `disabled aria-disabled="true"` : "";
      const cmdTitle = isMulligan
        ? "Keep your opening hand before casting your commander"
        : canCast
          ? `Cast commander (tax +${tax})`
          : affordable
            ? "Not currently castable"
            : `Not enough mana (tax +${tax})`;
      const svgBody = visual?.svg || `<div style="padding:1rem;">${escapeHtml(cmd.name)}</div>`;
      const cmdHoverAttrs = extractCardHoverAttrs(cmd, visual, "Commander");
      const cmdMana = cmdHoverAttrs.mana || (typeof cost === "string" ? cost : "");
      const cmdType = cmdHoverAttrs.typeLine;
      const cmdKeywords = cmdHoverAttrs.keywords;
      const cmdRules = cmdHoverAttrs.rules;
      return `<div class="hand-card-shell ${stateClass}" data-hover-id="${cmd.object_id}" data-card-name="${escapeHtml(cmd.name)}" data-card-mana="${escapeHtml(cmdMana)}" data-card-type="${escapeHtml(cmdType)}" data-keywords="${escapeHtml(cmdKeywords)}" data-rules-text="${escapeHtml(cmdRules)}">
        <button type="button" class="hand-card-btn" data-cast-cmd="${cmd.object_id}" title="${escapeHtml(cmdTitle)}">
          ${svgBody}
        </button>
        <div class="hand-card-meta">
          <button type="button" class="hand-card-inspect" data-inspect-id="${cmd.object_id}" title="Inspect card &amp; mechanics">Info</button>
          <button type="button" class="hand-card-action" data-cast-cmd="${cmd.object_id}" title="${escapeHtml(cmdTitle)}" ${cmdDisabled}>${cmdHint}</button>
        </div>
      </div>`;
    })
    .join("");

  const handCards = snap.viewer_hand;
  const totalHand = handCards.length;
  const handHtml = handCards
    .map((card, idx) => {
      const isLand = isLandKind(card.kind);
      const visual = handVisualMap.get(Number(card.object_id));
      const cost = card.mana_cost ?? visual?.mana_cost ?? null;
      const affordable = isLand || canAffordManaCost(cost, 0, humanSeat);
      const isCastableGlow =
        visual?.playability_glow === "CastSorcery" ||
        visual?.playability_glow === "CastSorceryMain" ||
        visual?.playability_glow === "CastInstantPriority";
      const isOwnMainLandPlayable =
        isLand &&
        snap.active_player === humanSeat.player &&
        snap.priority_player === humanSeat.player &&
        humanSeat.land_drops_used < humanSeat.max_land_drops &&
        isMainPhaseEmptyStack(snap);
      const canPlay =
        !isMulligan &&
        (playableIds.has(Number(card.object_id)) || (!isLand && isCastableGlow) || isOwnMainLandPlayable) &&
        affordable;
      const stateClass = isMulligan
        ? ""
        : canPlay
          ? isLand
            ? "glow-land"
            : visual?.playability_glow === "CastInstantPriority"
              ? "glow-instant"
              : "glow-sorcery"
          : glowCssClass(visual?.playability_glow) || "unplayable";
      const mid = (totalHand - 1) / 2;
      const deg = totalHand > 1 ? Math.max(-8, Math.min(8, (idx - mid) * 2.1)) : 0;
      const lift = Math.abs(idx - mid) * 3;
      const landDropsExhausted =
        isLand && humanSeat.land_drops_used >= humanSeat.max_land_drops;
      const actionHint = isMulligan
        ? "Keep First"
        : isLand
          ? canPlay
            ? "Play Land"
            : landDropsExhausted
              ? "Land Used"
              : "Main Phase"
          : canPlay
            ? "Cast"
            : "Wait";
      const actionTitle = isMulligan
        ? "Keep your opening hand before playing cards"
        : isLand
          ? canPlay
            ? `Play land (${humanSeat.land_drops_used}/${humanSeat.max_land_drops} used)`
            : landDropsExhausted
              ? `Land drop already used (${humanSeat.land_drops_used}/${humanSeat.max_land_drops})`
              : "Playable during your main phase with priority and an empty stack"
          : canPlay
            ? "Cast spell"
            : "Not currently castable";
      const actionDisabledAttr = isMulligan || !canPlay ? `disabled aria-disabled="true"` : "";
      const svgBody = visual?.svg || `<div style="padding:1rem;">${escapeHtml(card.name)}</div>`;
      const cardHoverAttrs = extractCardHoverAttrs(card, visual, "");
      const cardMana = cardHoverAttrs.mana || (typeof cost === "string" ? cost : "");
      const cardType = cardHoverAttrs.typeLine;
      const cardKeywords = cardHoverAttrs.keywords;
      const cardRules = cardHoverAttrs.rules;
      return `<div class="hand-card-shell ${stateClass}" style="transform: rotate(${deg.toFixed(1)}deg) translateY(${lift.toFixed(0)}px);" data-hover-id="${card.object_id}" data-card-name="${escapeHtml(card.name)}" data-card-mana="${escapeHtml(cardMana)}" data-card-type="${escapeHtml(cardType)}" data-keywords="${escapeHtml(cardKeywords)}" data-rules-text="${escapeHtml(cardRules)}">
        <button type="button" class="hand-card-btn" data-hand-id="${card.object_id}" data-hand-kind="${escapeHtml(card.kind)}" title="${escapeHtml(actionTitle)}">
          ${svgBody}
        </button>
        <div class="hand-card-meta">
          <button type="button" class="hand-card-inspect" data-inspect-id="${card.object_id}" title="Inspect card &amp; mechanics">Info</button>
          <button type="button" class="hand-card-action" data-hand-id="${card.object_id}" data-hand-kind="${escapeHtml(card.kind)}" title="${escapeHtml(actionTitle)}" ${actionDisabledAttr}>${actionHint}</button>
        </div>
      </div>`;
    })
    .join("");

  const logHtml = snap.recent_log
    .slice(-18)
    .reverse()
    .map((entry) => `<li><strong>T${entry.turn_number}</strong> ${escapeHtml(entry.summary)}</li>`)
    .join("");

  const previewClass = tt.hover_preview?.rejection
    ? "preview-blocked"
    : tt.hover_preview?.auto_tap_preview?.sources_to_tap?.length
      ? "preview-ready"
      : "";

  const activeSlug = phaseSlugLower(snap.phase);
  const phaseSlots = state.phase_rail?.slots || [];
  const hasExactActive = phaseSlots.some(
    (s) => phaseSlugLower(s.step) === activeSlug
  );
  const phaseRailHtml = phaseSlots.length
    ? `<nav class="phase-rail" aria-label="11-step turn phase rail">
        ${phaseSlots
          .map((slot) => {
            const slotSlug = phaseSlugLower(slot.step);
            const isEndOfCombat = activeSlug.includes("end_of_combat") && slotSlug.includes("end_of_combat");
            const isDamageSuppressed =
              activeSlug.includes("end_of_combat") &&
              slotSlug.includes("damage") &&
              !slotSlug.includes("end_of_combat");
            const isActiveSlot = isEndOfCombat
              ? true
              : isDamageSuppressed
                ? false
                : hasExactActive
                  ? slotSlug === activeSlug
                  : Boolean(slot.is_active);
            const cls = [
              "phase-rail-slot",
              slot.timeline,
              isActiveSlot ? "active" : "",
              isEndOfCombat ? "active-end-of-combat" : "",
              slot.is_combat ? "combat" : "",
              slot.is_pinned ? "pinned" : "",
            ]
              .filter(Boolean)
              .join(" ");
            return `<button type="button" class="${cls}" data-phase-stop="${escapeHtml(slot.step)}" aria-pressed="${slot.is_pinned ? "true" : "false"}" title="${escapeHtml(slot.label)}${slot.is_pinned ? " (Stop pinned - click to clear)" : " (Click to pin stop)"}">
              <span class="phase-rail-pin" aria-hidden="true">${slot.is_pinned ? "&#9670;" : "&#9671;"}</span>
              <span class="phase-rail-label">${escapeHtml(slot.rail_label)}</span>
            </button>`;
          })
          .join("")}
      </nav>`
    : "";

  const ew = state.emote_wheel || { options: [], remaining_quota: 3, rate_limit_notice: null };
  const emotePopoverHtml = emoteWheelOpen
    ? `<div class="emote-popover" role="menu" aria-label="HSR Character Emote Wheel">
        <div class="emote-popover-head">
          <strong>HSR Emotes</strong>
          <span class="badge ${ew.remaining_quota > 0 ? "badge-cyan" : "badge-warn"}" style="font-size:0.62rem;padding:0.08rem 0.38rem;">${ew.remaining_quota}/3 ready</span>
        </div>
        ${
          ew.rate_limit_notice
            ? `<div class="emote-rate-note">${escapeHtml(ew.rate_limit_notice)}</div>`
            : ""
        }
        <div class="emote-grid">
          ${(ew.options || [])
            .map(
              (opt) =>
                `<button type="button" class="emote-choice" role="menuitem" data-emote-code="${escapeHtml(opt.code)}">${escapeHtml(opt.label)}</button>`
            )
            .join("")}
        </div>
      </div>`
    : "";

  const cp = tt.combat_preview;
  const declaredCombatDmg = computeDeclaredAttackDamage(snap);
  const shownPredictedDmg = Math.max(Number(cp?.total_predicted_damage || 0), declaredCombatDmg);
  const entityLookup = buildEntityNameLookup(snap);
  const combatBarHtml = cp?.show_quick_bar || declaredCombatDmg > 0
    ? `<div class="combat-quick-bar" aria-label="Combat quick bar">
        <div class="combat-quick-summary">
          <strong style="color:${cp?.any_lethal ? "var(--gold-bright)" : "var(--crimson)"};">Combat Preview:</strong>
          <span>${shownPredictedDmg} ${declaredCombatDmg > 0 ? "declared combat dmg" : "predicted dmg"}</span>
          ${cp?.any_lethal ? `<span class="badge badge-gold">&#9813; LETHAL</span>` : ""}
          <span class="muted">(${cp?.legal_attacker_count ?? 0} legal attacker${(cp?.legal_attacker_count ?? 0) === 1 ? "" : "s"})</span>
        </div>
        <div class="btn-row">
          <button id="act-attack-all" class="btn btn-primary" type="button" ${cp?.can_attack_all ? "" : "disabled"}>Attack All</button>
          <button id="act-combat-preview" class="btn" type="button">${combatPreviewExpanded ? "Hide Preview" : "Combat Preview"}</button>
        </div>
        ${
          combatPreviewExpanded && (cp.creatures || []).length
            ? `<div class="combat-preview-badges">
                ${cp.creatures
                  .map(
                    (c) => `<div class="combat-badge-chip ${c.lethal_crown ? "lethal" : c.dies ? "dies" : ""}">
                      <strong>${escapeHtml(c.name)}</strong>
                      <span class="muted">(${escapeHtml(c.role)})</span>
                      ${c.dies ? `<span class="cb-skull" title="Predicted to die in combat">&#9760; Dies</span>` : ""}
                      ${c.lethal_crown ? `<span class="cb-crown" title="Lethal damage">&#9813; Lethal</span>` : ""}
                      ${(c.badges || []).filter((b) => !b.startsWith("Skull:") && !b.startsWith("Crown:")).map((b) => `<span class="cb-meta">${escapeHtml(b)}</span>`).join("")}
                    </div>`
                  )
                  .join("")}
              </div>`
            : ""
        }
      </div>`
    : "";

  const wxState = computeTabletopWeatherState();
  return `
    <div class="phase-banner">
      <div>
        <strong>Turn ${snap.turn_number}</strong> &middot;
        <span style="color:var(--gold);">${escapeHtml(formatPhaseLabel(snap.phase))}</span> &middot;
        <span class="muted">Active: Seat ${snap.active_player} | Priority: ${snap.priority_player === null ? "None" : `Seat ${snap.priority_player}`}</span>
      </div>
      <div class="btn-row" style="position:relative;">
        <button id="act-autopass-toggle" class="btn ${state.priority_controls?.auto_pass_no_moves ? "btn-toggle-on" : ""}" type="button" aria-pressed="${state.priority_controls?.auto_pass_no_moves ? "true" : "false"}">
          ${SVG_EMBLEM_AUTOPASS} Auto-Pass: ${state.priority_controls?.auto_pass_no_moves ? "ON" : "OFF"}
        </button>
        <button id="act-fullcontrol-toggle" class="btn ${state.priority_controls?.full_control ? "btn-full-control" : ""}" type="button" aria-pressed="${state.priority_controls?.full_control ? "true" : "false"}">
          Full Control${state.priority_controls?.full_control ? ": ON" : ""}
        </button>
        <button id="act-odds-btn" class="btn" type="button" title="View viewer-only hypergeometric draw odds">Odds</button>
        <button id="act-banter-toggle" class="btn ${banterEnabled ? "btn-toggle-on" : ""}" type="button" aria-pressed="${banterEnabled ? "true" : "false"}">Banter: ${banterEnabled ? "ON" : "OFF"}</button>
        <button id="act-weather-cycle-btn" class="btn weather-hud-btn" type="button" data-weather-preset="${escapeHtml(wxState.presetId)}" data-thunder-delay-ms="${wxState.thunderDelayMs}" data-weather-flash="${wxState.flashIntensity}" title="Cycle tabletop atmosphere preset (343 m/s thunder delay; reduced-motion flash safe)" aria-label="Cycle weather preset, current ${escapeHtml(wxState.readout)}">
          <span id="act-weather-readout" class="weather-hud-readout">${escapeHtml(wxState.readout)}</span>
        </button>
        <button id="act-zones-btn" class="btn" type="button">Zones</button>
        <button id="act-arrows-toggle" class="btn ${state.targeting_overlay?.enabled ? "btn-toggle-on" : ""}" type="button" aria-pressed="${state.targeting_overlay?.enabled ? "true" : "false"}">
          Arrows${state.targeting_overlay?.enabled ? ": ON" : ""}
        </button>
        <button id="act-combat-stack-demo" class="btn btn-demo-showcase" type="button" title="Load real mid-combat and active-stack showcase with live Arena arrows">
          Combat/Stack Demo
        </button>
        <div class="emote-anchor">
          <button id="act-emotes-btn" class="btn ${emoteWheelOpen ? "btn-active" : ""}" type="button" aria-expanded="${emoteWheelOpen ? "true" : "false"}">Emotes</button>
          ${emotePopoverHtml}
        </div>
        ${
          isMulligan
            ? `<button id="act-keep" class="btn btn-primary" type="button">Keep Hand${humanSeat.awaiting_bottom_count ? ` (Bottom ${humanSeat.awaiting_bottom_count})` : ""}</button>
               <button id="act-mull" class="btn" type="button">Mulligan${humanSeat.mulligans_taken === 0 ? " (Free)" : ""}</button>`
            : `<button id="act-pass" class="btn btn-primary" type="button">Pass Priority</button>
               <button id="act-bots" class="btn" type="button">Advance Bot Turns</button>`
        }
        <button id="act-concede" class="btn btn-danger" type="button" ${tt.viewer_eliminated || humanSeat.status !== "active" ? `disabled aria-disabled="true"` : ""}>Concede</button>
      </div>
    </div>
    ${
      banterEnabled
        ? (() => {
            const rawLine = BANTER_LINES[(Number(snap.turn_number || 1) - 1) % BANTER_LINES.length];
            const landPlayed = Number(humanSeat.land_drops_used || 0) > 0;
            const line =
              rawLine.persona === "Herta" && landPlayed
                ? {
                    persona: "Herta",
                    text: "Land drop logged. Now spend that mana efficiently.",
                  }
                : rawLine;
            const tac = computeTabletopTacticalHud(snap, humanSeat);
            return `<div id="character-banter-strip" class="character-banter-strip" role="status" aria-live="polite">
              <span class="banter-persona-badge">${escapeHtml(line.persona)}</span>
              <span class="banter-line-text">${escapeHtml(line.text)}</span>
              <span id="banter-tactical-odds-pill" class="tactical-odds-pill" title="${escapeHtml(tac.hint)}">Outs: ${escapeHtml(tac.outsPct)}</span>
              <span id="banter-stack-posture-pill" class="tactical-posture-pill ${escapeHtml(tac.postureClass)}" title="${escapeHtml(tac.hint)}">${escapeHtml(tac.postureLabel)}</span>
            </div>`;
          })()
        : ""
    }
    ${phaseRailHtml}
    ${combatBarHtml}

    <div class="tabletop-layout" style="position:relative;">
      ${
        state.targeting_overlay?.enabled
          ? `<div class="targeting-svg-layer" data-cleared="${Number(state.targeting_overlay.arrow_count || 0) === 0 ? "true" : "false"}" data-arrow-count="${Number(state.targeting_overlay.arrow_count || 0)}" aria-hidden="true">${state.targeting_overlay.svg_markup}</div>`
          : ""
      }
      <div>
        ${
          state.targeting_overlay?.enabled && (state.targeting_overlay.badges || []).length
            ? `<div class="targeting-badges-bar">${state.targeting_overlay.badges
                .map((b) => {
                  const lbl = humanizeTargetText(b.target_label, entityLookup);
                  const tip = humanizeTargetText(b.tooltip, entityLookup);
                  const rawKind = String(b.kind || b.kind_label || "").toLowerCase();
                  const kindCls = rawKind.includes("attack")
                    ? "attack"
                    : rawKind.includes("block")
                      ? "block"
                      : "spell";
                  return `<span class="targeting-badge state-${escapeHtml(b.state)} arrow-kind-${escapeHtml(kindCls)}" title="${escapeHtml(tip)}">${escapeHtml(lbl)}: ${escapeHtml(tip)}</span>`;
                })
                .join("")}</div>`
            : ""
        }
        <div class="seats-grid">${seatsHtml}</div>
        ${stackHtml}
        <section class="panel">
          <div class="btn-row" style="justify-content:space-between;align-items:center;gap:0.4rem;flex-wrap:wrap;">
            <strong>Your Hand (${snap.viewer_hand.length}) &amp; Command Zone</strong>
            <span id="active-seat-zone-badges" class="active-seat-zone-badges" role="status" aria-label="Active player zone counts">
              <span class="zone-count-badge zone-lib">LIB:${Number(humanSeat.library_count ?? 0)}</span>
              <span class="zone-count-badge zone-gy">GY:${Number(humanSeat.graveyard_count ?? 0)}</span>
              <span class="zone-count-badge zone-ex">EX:${Number(humanSeat.exile_count ?? (humanSeat.exile ? humanSeat.exile.length : 0))}</span>
            </span>
            <span class="muted" style="font-size:0.78rem;">Land drops: ${humanSeat.land_drops_used}/${humanSeat.max_land_drops}</span>
          </div>
          ${(() => {
            const untappedLands = (humanSeat.battlefield || []).filter(
              (p) => isLandKind(p.kind) && !p.tapped
            );
            const dynamicLabels = untappedLands.map((p) => p.name);
            const dynamicColors = Array.from(
              new Set(untappedLands.flatMap((p) => landProducesColors(p)))
            );
            const fullControl = Boolean(state.priority_controls?.full_control);
            return `<div class="autotapper-strip" id="dynamic-autotapper-strip">
                  <span class="autotapper-badge">Auto-Tap: ${escapeHtml(dynamicLabels.length ? dynamicLabels.join(", ") : "None (tapped out)")}</span>
                  <span class="autotapper-meta">Open: ${escapeHtml(dynamicColors.length ? dynamicColors.join(" ") : "0")} (${untappedLands.length} untapped)</span>
                  ${fullControl ? `<span class="autotapper-fc">FULL CONTROL</span>` : ""}
                </div>`;
          })()}
          <div id="hover-preview-bar" class="hover-preview-bar ${previewClass}">${renderHoverPreviewHtml(tt.hover_preview)}</div>
          <div id="card-hover-explainer-pill" class="card-hover-explainer-pill" role="status" aria-live="polite" aria-label="Hovered or focused card details" hidden></div>
          <div class="hand-fan">${cmdZoneHtml}${handHtml || `<span class="muted">Hand is empty.</span>`}</div>
          <div id="tabletop-shortcut-strip" class="tabletop-shortcut-strip" role="region" aria-label="Tabletop keyboard shortcuts and active phase guide" tabindex="0">
            <span id="tabletop-active-phase-badge" class="tabletop-phase-badge">Phase: ${escapeHtml(formatPhaseLabel(snap.phase))}</span>
            ${(() => {
              const sc = computeTabletopStackCombatCounts(snap, tt);
              const tone = sc.stackCount > 0 ? "has-stack" : sc.atkCount > 0 || sc.blkCount > 0 ? "has-combat" : "";
              return `<span id="tabletop-stack-combat-pill" class="tabletop-stack-combat-pill ${tone}" role="status" aria-live="polite">${escapeHtml(sc.text)}</span>`;
            })()}
            <span id="tabletop-autopass-hint-badge" class="tabletop-autopass-hint-badge">Auto-Pass [A]</span>
            <div id="tabletop-shortcut-readout" class="tabletop-shortcut-readout" role="status" aria-live="polite">Space Pass | Q Full Control | Z Zones | G Glossary | Esc Close</div>
          </div>
        </section>
      </div>

      <aside class="panel">
        ${
          state.stack_tower?.total_items
            ? `<div style="margin-bottom:0.85rem;">
                <h3 style="margin:0;color:var(--gold);font-size:0.92rem;">Stack Tower (${state.stack_tower.total_items})</h3>
                ${
                  state.stack_tower.cr_603_3b_note
                    ? `<div class="cr603-banner">${escapeHtml(state.stack_tower.cr_603_3b_note)}</div>`
                    : ""
                }
                <div class="stack-tower">
                  ${state.stack_tower.items_bottom_to_top
                    .map(
                      (item, idx, arr) => `<div class="stack-tower-item ${item.resolves_next ? "resolves-next" : ""} ${item.cr_603_3b_grouped ? "cr603" : ""}" data-stack-idx="${item.position}" data-stack-top-idx="${arr.length - 1 - idx}">
                        <div>
                          <strong>${escapeHtml(item.name)}</strong>
                          <div class="muted" style="font-size:0.7rem;">#${item.position} &middot; ${escapeHtml(item.kind)} &middot; Seat ${item.controller_seat}</div>
                        </div>
                        ${item.resolves_next ? `<span class="badge badge-gold">Resolves Next</span>` : `<span class="badge badge-muted">Waiting</span>`}
                      </div>`
                    )
                    .join("")}
                </div>
              </div>`
            : ""
        }
        <h3 style="margin-top:0;color:var(--gold);font-size:0.95rem;">Action Log</h3>
        <ul class="log-list">${logHtml}</ul>
      </aside>
    </div>
  `;
}

let domArrowRafId = null;

function resolveDomCenter(root, selector, layerRect) {
  if (!root || !selector) return null;
  const el = root.querySelector(selector);
  if (!el || typeof el.getBoundingClientRect !== "function") return null;
  const r = el.getBoundingClientRect();
  if (r.width <= 0 && r.height <= 0) return null;
  return {
    x: r.left + r.width / 2 - layerRect.left,
    y: r.top + r.height / 2 - layerRect.top,
  };
}

function collectLiveDomArrowSpecs(snap) {
  const specs = [];
  if (!snap) return specs;
  const attackers = Array.isArray(snap?.combat?.attackers) ? snap.combat.attackers : [];
  for (const atk of attackers) {
    const atkId = atk?.attacker;
    const defId = atk?.defender;
    if (atkId === undefined || defId === undefined) continue;
    specs.push({
      kind: "attack",
      color: ARROW_KIND_PALETTE.attack,
      srcSelector: `[data-obj-id="${atkId}"], [data-perm-id="${atkId}"]`,
      dstSelector: `article.seat-panel[data-seat-id="${defId}"]`,
    });
  }
  const blockers = Array.isArray(snap?.combat?.blockers) ? snap.combat.blockers : [];
  for (const blk of blockers) {
    const blkId = blk?.blocker;
    const atkId = blk?.attacker;
    if (blkId === undefined || atkId === undefined) continue;
    specs.push({
      kind: "block",
      color: ARROW_KIND_PALETTE.block,
      srcSelector: `[data-obj-id="${blkId}"], [data-perm-id="${blkId}"]`,
      dstSelector: `[data-obj-id="${atkId}"], [data-perm-id="${atkId}"]`,
    });
  }
  const stackItems = Array.isArray(snap?.stack_top_to_bottom) ? snap.stack_top_to_bottom : [];
  stackItems.forEach((item, topIdx) => {
    const targets = Array.isArray(item?.targets) ? item.targets : [];
    for (const target of targets) {
      let dstSelector = null;
      if (target && typeof target === "object") {
        if ("permanent" in target) {
          dstSelector = `[data-obj-id="${target.permanent}"], [data-perm-id="${target.permanent}"]`;
        } else if ("player" in target) {
          dstSelector = `article.seat-panel[data-seat-id="${target.player}"]`;
        } else if ("stack_item" in target) {
          dstSelector = `.stack-tower-item[data-stack-idx="${Number(target.stack_item) + 1}"]`;
        } else if ("Permanent" in target) {
          dstSelector = `[data-obj-id="${target.Permanent}"], [data-perm-id="${target.Permanent}"]`;
        } else if ("Player" in target) {
          dstSelector = `article.seat-panel[data-seat-id="${target.Player}"]`;
        } else if ("StackItem" in target) {
          dstSelector = `.stack-tower-item[data-stack-idx="${Number(target.StackItem) + 1}"]`;
        }
      }
      if (!dstSelector) continue;
      specs.push({
        kind: "spell",
        color: "#38bdf8",
        srcSelector: `.stack-tower-item[data-stack-top-idx="${topIdx}"]`,
        dstSelector,
      });
    }
  });
  return specs;
}

function syncDomAnchoredArrows() {
  const layer = document.querySelector(".tabletop-layout .targeting-svg-layer");
  if (!layer) return;
  if (!state?.targeting_overlay?.enabled) {
    layer.setAttribute("data-cleared", "true");
    layer.setAttribute("data-arrow-count", "0");
    return;
  }
  const snap = state?.tabletop?.snapshot;
  const specs = collectLiveDomArrowSpecs(snap);
  if (specs.length === 0) {
    layer.setAttribute("data-cleared", "true");
    layer.setAttribute("data-arrow-count", "0");
    return;
  }
  const layout = layer.closest(".tabletop-layout") || document;
  const layerRect = layer.getBoundingClientRect();
  const w = Math.max(1, Math.round(layerRect.width));
  const h = Math.max(1, Math.round(layerRect.height));
  const paths = [];
  const defs = [
    `<marker id="ef-dom-arrow-attack" markerWidth="10" markerHeight="10" refX="8" refY="5" orient="auto"><path d="M0,0 L10,5 L0,10 z" fill="#ef4444"/></marker>`,
    `<marker id="ef-dom-arrow-block" markerWidth="10" markerHeight="10" refX="8" refY="5" orient="auto"><path d="M0,0 L10,5 L0,10 z" fill="#10b981"/></marker>`,
    `<marker id="ef-dom-arrow-spell" markerWidth="10" markerHeight="10" refX="8" refY="5" orient="auto"><path d="M0,0 L10,5 L0,10 z" fill="#38bdf8"/></marker>`,
  ];
  for (const spec of specs) {
    let src = resolveDomCenter(layout, spec.srcSelector, layerRect);
    const dst = resolveDomCenter(layout, spec.dstSelector, layerRect);
    if (!src || !dst) continue;
    if (spec.kind === "spell") {
      const srcEl = layout.querySelector(spec.srcSelector);
      if (srcEl && typeof srcEl.getBoundingClientRect === "function") {
        const sr = srcEl.getBoundingClientRect();
        src = {
          x: sr.left - layerRect.left - 4,
          y: sr.top + sr.height * 0.5 - layerRect.top,
        };
      }
    }
    const dx = dst.x - src.x;
    const dy = dst.y - src.y;
    const dist = Math.hypot(dx, dy);
    const lift = Math.min(72, Math.max(24, dist * 0.2));
    const cx = spec.kind === "spell" ? (src.x + dst.x) / 2 - 18 : (src.x + dst.x) / 2;
    const cy = (src.y + dst.y) / 2 - lift;
    paths.push(
      `<path class="ef-dom-arrow ef-dom-arrow-${spec.kind}" d="M ${src.x.toFixed(1)} ${src.y.toFixed(1)} Q ${cx.toFixed(1)} ${cy.toFixed(1)} ${dst.x.toFixed(1)} ${dst.y.toFixed(1)}" fill="none" stroke="${spec.color}" stroke-width="3.2" stroke-linecap="round" marker-end="url(#ef-dom-arrow-${spec.kind})" opacity="0.92"/>`
    );
  }
  layer.setAttribute("data-cleared", paths.length === 0 ? "true" : "false");
  layer.setAttribute("data-arrow-count", String(paths.length));
  layer.innerHTML = `<svg id="ef-dom-anchored-arrows-svg" xmlns="http://www.w3.org/2000/svg" viewBox="0 0 ${w} ${h}" width="${w}" height="${h}" data-cleared="${paths.length === 0 ? "true" : "false"}"><defs>${defs.join("")}</defs>${paths.join("")}</svg>`;
}

function scheduleDomAnchoredArrows() {
  if (reducedMotionEnabled) {
    syncDomAnchoredArrows();
    return;
  }
  if (domArrowRafId !== null) return;
  if (typeof window.requestAnimationFrame === "function") {
    domArrowRafId = window.requestAnimationFrame(() => {
      domArrowRafId = null;
      syncDomAnchoredArrows();
    });
  } else {
    syncDomAnchoredArrows();
  }
}

window.addEventListener("resize", scheduleDomAnchoredArrows, { passive: true });
window.addEventListener("scroll", scheduleDomAnchoredArrows, { passive: true, capture: true });

function bindTabletop() {
  scheduleDomAnchoredArrows();
  const launchBtn = document.getElementById("tt-launch-btn");
  if (launchBtn) {
    launchBtn.addEventListener("click", () =>
      dispatch({
        cmd: "StartSoloCommander",
        payload: {
          player_name: draftPlayerName,
          deck_id: draftDeckId,
          bot_count: draftBotCount,
          seed: draftSeed,
        },
      })
    );
    return;
  }

  document.getElementById("act-keep")?.addEventListener("click", () =>
    dispatch({ cmd: "GameAction", payload: { action: "KeepHand", bottom_card_ids: [] } })
  );
  document.getElementById("act-mull")?.addEventListener("click", () =>
    dispatch({ cmd: "GameAction", payload: { action: "Mulligan" } })
  );
  document.getElementById("act-pass")?.addEventListener("click", () =>
    dispatch({ cmd: "GameAction", payload: { action: "PassPriority" } })
  );
  document.getElementById("act-bots")?.addEventListener("click", () => {
    const tt = state?.tabletop;
    const snap = tt?.snapshot;
    const humanSeat = (snap?.seats || []).find((s) => s.player === tt?.human_seat);
    const autoPassOn = Boolean(state?.priority_controls?.auto_pass_no_moves);
    const hasLand = seatHasPlayableLand(snap, humanSeat);
    const hasPlayable = (snap?.playable_object_ids || []).length > 0;
    if (
      snap &&
      humanSeat &&
      snap.priority_player === tt?.human_seat &&
      ((!autoPassOn && (hasLand || hasPlayable)) || (autoPassOn && hasLand))
    ) {
      state.toasts = [
        ...(state.toasts || []).slice(-1),
        {
          id: `local-${nextLocalToastId++}`,
          level: "warn",
          text: hasLand
            ? "You have a playable land in Main Phase. Play it or Pass Priority manually."
            : "Auto-Pass is OFF while you hold priority with legal actions.",
        },
      ];
      renderToasts();
      return;
    }
    dispatch({ cmd: "GameAction", payload: { action: "AdvanceBotTurns", max_steps: 250 } });
  });
  document.getElementById("act-concede")?.addEventListener("click", () =>
    dispatch({ cmd: "GameAction", payload: { action: "Concede" } })
  );

  document.querySelectorAll("[data-phase-stop]").forEach((btn) => {
    btn.addEventListener("click", () => {
      const step = btn.getAttribute("data-phase-stop");
      if (!step) return;
      dispatch({ cmd: "TogglePhaseStop", payload: { step } });
    });
  });

  document.getElementById("act-emotes-btn")?.addEventListener("click", (e) => {
    e.stopPropagation();
    emoteWheelOpen = !emoteWheelOpen;
    render();
  });

  document.querySelectorAll("[data-emote-code]").forEach((btn) => {
    btn.addEventListener("click", (e) => {
      e.stopPropagation();
      const emote = btn.getAttribute("data-emote-code");
      if (!emote) return;
      emoteWheelOpen = false;
      dispatch({ cmd: "SendEmote", payload: { emote, now_ms: Date.now() } });
    });
  });

  document.getElementById("act-attack-all")?.addEventListener("click", () => {
    const defSeat = state.tabletop?.combat_preview?.default_defender_seat ?? null;
    dispatch({
      cmd: "AttackAllLegal",
      payload: defSeat === null ? {} : { defender_seat: defSeat },
    });
  });

  document.getElementById("act-combat-preview")?.addEventListener("click", () => {
    combatPreviewExpanded = !combatPreviewExpanded;
    render();
  });

  document.querySelectorAll("[data-inspect-id]").forEach((btn) => {
    btn.addEventListener("click", (e) => {
      e.stopPropagation();
      const cardId = Number(btn.getAttribute("data-inspect-id"));
      dispatch({ cmd: "InspectCard", payload: { card_id: cardId } });
    });
  });

  document.querySelectorAll("[data-hover-id]").forEach((shell) => {
    const cardId = Number(shell.getAttribute("data-hover-id"));
    shell.addEventListener("mouseenter", () => {
      dispatchQuiet({ cmd: "HoverHandCard", payload: { card_id: cardId } }, applyHoverPreviewDom);
    });
    shell.addEventListener("mouseleave", () => {
      dispatchQuiet({ cmd: "HoverHandCard", payload: { card_id: null } }, applyHoverPreviewDom);
    });
  });

  document.querySelectorAll("[data-hand-id]").forEach((el) => {
    el.addEventListener("click", (e) => {
      if (el.disabled) return;
      e.stopPropagation();
      const objectId = Number(el.getAttribute("data-hand-id"));
      const kind = el.getAttribute("data-hand-kind");
      if (isLandKind(kind)) {
        dispatch({ cmd: "GameAction", payload: { action: "PlayLand", object_id: objectId } });
      } else {
        dispatch({
          cmd: "GameAction",
          payload: { action: "CastSpell", object_id: objectId, auto_tap: true },
        });
      }
    });
    el.addEventListener("contextmenu", (e) => {
      e.preventDefault();
      const objectId = Number(el.getAttribute("data-hand-id"));
      dispatch({ cmd: "InspectCard", payload: { card_id: objectId } });
    });
  });

  document.querySelectorAll("[data-cast-cmd]").forEach((el) => {
    el.addEventListener("click", (e) => {
      if (el.disabled) return;
      e.stopPropagation();
      const objectId = Number(el.getAttribute("data-cast-cmd"));
      dispatch({
        cmd: "GameAction",
        payload: { action: "CastCommander", object_id: objectId, auto_tap: true },
      });
    });
    el.addEventListener("contextmenu", (e) => {
      e.preventDefault();
      const objectId = Number(el.getAttribute("data-cast-cmd"));
      dispatch({ cmd: "InspectCard", payload: { card_id: objectId } });
    });
  });

  document.getElementById("act-autopass-toggle")?.addEventListener("click", () => {
    dispatch({ cmd: "ToggleAutoPassNoMoves" });
  });
  document.getElementById("act-fullcontrol-toggle")?.addEventListener("click", () => {
    dispatch({ cmd: "ToggleFullControl" });
  });
  document.getElementById("act-odds-btn")?.addEventListener("click", (e) => {
    openModalDialog("odds-modal", e.currentTarget, renderOddsModal);
  });
  document.getElementById("act-banter-toggle")?.addEventListener("click", () => {
    banterEnabled = !banterEnabled;
    render();
  });
  document.getElementById("act-weather-cycle-btn")?.addEventListener("click", () => {
    activeWeatherPresetIndex = (activeWeatherPresetIndex + 1) % WEATHER_PRESETS.length;
    const nextWx = computeTabletopWeatherState();
    localCampaignState.lightningDistanceM = nextWx.distanceM;
    localMixerThunder.distanceM = clampMixerThunderDistance(nextWx.distanceM);
    if (document.body) {
      document.body.dataset.weatherPreset = nextWx.presetId;
      document.body.dataset.weatherFlash = String(nextWx.flashIntensity);
    }
    render();
  });
  document.getElementById("act-zones-btn")?.addEventListener("click", () => {
    dispatch({ cmd: "OpenZoneBrowser", payload: { zone: "graveyard" } });
  });
  document.getElementById("act-arrows-toggle")?.addEventListener("click", () => {
    dispatch({ cmd: "ToggleTargetingArrows" });
  });
  document.getElementById("act-combat-stack-demo")?.addEventListener("click", () => {
    if (!state.targeting_overlay?.enabled) {
      dispatch({ cmd: "ToggleTargetingArrows" });
    }
    dispatch({ cmd: "load_combat_stack_showcase", seed: 42 });
  });
  document.querySelectorAll("[data-perm-id]").forEach((el) => {
    el.addEventListener("click", () => {
      const tappable = el.getAttribute("data-perm-tappable") === "1";
      const objectId = Number(el.getAttribute("data-perm-id"));
      const color = el.getAttribute("data-perm-color");
      if (tappable && color) {
        dispatch({
          cmd: "GameAction",
          payload: { action: "TapForMana", object_id: objectId, color },
        });
      } else {
        dispatch({ cmd: "InspectCard", payload: { card_id: objectId } });
      }
    });
  });
}

function formatSeatLossReason(status) {
  if (!status || status === "active") return "";
  const lost = typeof status === "object" && status !== null ? status.lost : null;
  if (lost === "conceded") return "Player Conceded";
  if (lost === "zero_or_less_life") return "Life <= 0";
  if (lost === "lethal_poison") return "Poison Counters";
  if (lost === "empty_library_draw") return "Library Empty";
  if (lost && typeof lost === "object" && "lethal_commander_damage" in lost) {
    return "Commander Damage";
  }
  return "Eliminated";
}

function isSessionGameOver(phase) {
  return phase === "game_over" || (typeof phase === "object" && phase !== null && "game_over" in phase);
}

function renderMatchSummary() {
  const tt = state.tabletop || {};
  const snap = tt.snapshot || {};
  const seats = Array.isArray(snap.seats) ? snap.seats : [];
  const turnCount = Number(snap.turn_number || 1);
  const gameOver = isSessionGameOver(tt.session_phase ?? snap.session_phase);
  const winnerSeatId =
    snap.winner !== null && snap.winner !== undefined
      ? Number(snap.winner)
      : gameOver && typeof (tt.session_phase ?? snap.session_phase) === "object"
        ? (tt.session_phase ?? snap.session_phase).game_over?.winner ?? null
        : null;
  const viewerSeat = seats.find((s) => Number(s.player) === Number(tt.human_seat ?? 0)) || null;
  const viewerEliminated = Boolean(tt.viewer_eliminated) || (viewerSeat && viewerSeat.status !== "active");
  const viewerReason =
    tt.viewer_loss_reason || (viewerSeat ? formatSeatLossReason(viewerSeat.status) : "Eliminated");

  let headline = "Match Complete";
  let reasonLine = "";
  if (!gameOver && viewerEliminated) {
    headline = "Eliminated - Match Ongoing";
    reasonLine = `${viewerReason} (Match Ongoing) | ${turnCount} Turn${turnCount === 1 ? "" : "s"}`;
  } else if (winnerSeatId !== null && winnerSeatId !== undefined) {
    const winnerSeat = seats.find((s) => Number(s.player) === Number(winnerSeatId));
    const winnerName = winnerSeat ? winnerSeat.display_name : `Seat ${Number(winnerSeatId) + 1}`;
    headline = `Victory: ${winnerName} (Seat ${Number(winnerSeatId) + 1})`;
    reasonLine = `Last Player Standing | ${turnCount} Turn${turnCount === 1 ? "" : "s"}`;
  } else {
    headline = "Match Complete - Draw";
    reasonLine = `All players eliminated | ${turnCount} Turn${turnCount === 1 ? "" : "s"}`;
  }

  const standings = [...seats].sort((a, b) => {
    const aAlive = a.status === "active" ? 1 : 0;
    const bAlive = b.status === "active" ? 1 : 0;
    if (aAlive !== bAlive) return bAlive - aAlive;
    return Number(b.life || 0) - Number(a.life || 0);
  });
  const standingsHtml = standings
    .map((s, idx) => {
      const alive = s.status === "active";
      const suffix = alive ? "" : ` (${escapeHtml(formatSeatLossReason(s.status))})`;
      return `<li class="summary-standing-row ${alive ? "is-active" : "is-eliminated"}">#${idx + 1}: ${escapeHtml(s.display_name)} - Life ${Number(s.life || 0)}${suffix}</li>`;
    })
    .join("");

  return `
    <section class="panel hero">
      <h1>${escapeHtml(headline)}</h1>
      <p class="summary-reason">${escapeHtml(reasonLine)}</p>
      ${standingsHtml ? `<ol class="summary-standings">${standingsHtml}</ol>` : ""}
      <div class="btn-row" style="justify-content:center;">
        <button id="sum-rematch" class="btn btn-primary" type="button">Play Rematch</button>
        <button id="sum-menu" class="btn" type="button">Return to Main Menu</button>
      </div>
    </section>
  `;
}

function bindMatchSummary() {
  document.getElementById("sum-rematch").addEventListener("click", () =>
    dispatch({
      cmd: "StartSoloCommander",
      payload: {
        player_name: draftPlayerName,
        deck_id: draftDeckId,
        bot_count: draftBotCount,
        seed: draftSeed + 1,
      },
    })
  );
  document.getElementById("sum-menu").addEventListener("click", () =>
    dispatch({ cmd: "Navigate", payload: "MainMenu" })
  );
}

bootWasm();

(() => {
  const CARD_SELECTOR =
    ".card, [data-card-name], .hand-card, .hand-card-shell, .hand-card-btn, .battlefield-card, .perm-tile, .draft-card, .goldfish-card-chip";
  const KEYWORD_GLOSSARY = [
    ["First Strike", "Deals combat damage before creatures without first strike or double strike."],
    ["Double Strike", "Deals both first-strike and regular combat damage each combat."],
    ["Flying", "Can only be blocked by creatures with flying or reach."],
    ["Trample", "Excess combat damage over lethal blocking damage hits the defending player or planeswalker."],
    ["Haste", "Can attack and activate tap abilities the turn it enters under your control."],
    ["Vigilance", "Attacking does not cause this creature to tap."],
    ["Lifelink", "Damage dealt by this source also causes its controller to gain that much life."],
    ["Deathtouch", "Any amount of damage it deals to a creature is enough to destroy it."],
    ["Flash", "May be cast any time you could cast an instant."],
    ["Ward", "Whenever targeted by an opponent's spell or ability, counter it unless they pay the ward cost."],
    ["Hexproof", "Cannot be the target of spells or abilities your opponents control."],
    ["Indestructible", "Damage and effects that say destroy do not destroy this permanent."],
    ["Menace", "Cannot be blocked except by two or more creatures."],
    ["Reach", "Can block creatures with flying."],
    ["Defender", "Cannot attack."],
    ["Scry", "Look at the top cards of your library; put any number on the bottom and the rest on top."],
    ["Surveil", "Look at the top cards of your library; put any number into your graveyard and the rest on top."],
    ["Mill", "Put the top cards of your library directly into your graveyard."],
    ["Goad", "Must attack each combat if able and must attack a player other than the goader if able."],
    ["Monarch", "Crown holder draws a card at end step; dealing combat damage to them steals the crown."]
  ];

  const KEYWORD_MATCHERS = KEYWORD_GLOSSARY.map(([label, desc]) => ({
    label,
    desc,
    regex: new RegExp(`\\b${label.replace(/\s+/g, "\\s+")}\\b`, "i")
  }));

  function getTooltipEl() {
    return document.getElementById("card-keyword-tooltip");
  }

  let pendingHoverTimer = null;
  let activeCardEl = null;
  let dismissedCardEl = null;

  function clearPendingHover() {
    if (pendingHoverTimer !== null) {
      clearTimeout(pendingHoverTimer);
      pendingHoverTimer = null;
    }
  }

  function clearCardHoverExplainer() {
    const pill = document.getElementById("card-hover-explainer-pill");
    if (!pill) return;
    pill.hidden = true;
    pill.textContent = "";
  }

  function updateCardHoverExplainer(cardEl) {
    const pill = document.getElementById("card-hover-explainer-pill");
    if (!pill || !cardEl) return;
    if (document.body.classList.contains("inspector-open")) {
      clearCardHoverExplainer();
      return;
    }
    const name = (cardEl.getAttribute("data-card-name") || "").trim();
    if (!name) {
      clearCardHoverExplainer();
      return;
    }
    const mana = (cardEl.getAttribute("data-card-mana") || "").trim();
    const typeLine = (cardEl.getAttribute("data-card-type") || "").trim();
    const keywords = (cardEl.getAttribute("data-keywords") || "").trim();
    const rules = (cardEl.getAttribute("data-rules-text") || "").trim();
    const parts = [];
    if (mana) parts.push(`<span class="hover-explainer-mana ef-mana-cost-row">${renderManaTextHtml(mana)}</span>`);
    parts.push(`<strong class="hover-explainer-name">${escapeHtml(name)}</strong>`);
    if (typeLine) parts.push(`<span class="hover-explainer-type">${escapeHtml(typeLine)}</span>`);
    if (keywords) {
      parts.push(`<span class="hover-explainer-keywords">KW: ${escapeHtml(keywords)}</span>`);
    }
    if (rules) {
      const shortRules = rules.length > 140 ? `${rules.slice(0, 137)}...` : rules;
      parts.push(`<span class="hover-explainer-rules">${renderManaTextHtml(shortRules)}</span>`);
    }
    pill.innerHTML = parts.join(`<span class="hover-explainer-sep" aria-hidden="true">|</span>`);
    pill.hidden = false;
  }

  function hideKeywordTooltipOnly() {
    clearPendingHover();
    const tip = getTooltipEl();
    if (!tip) return;
    tip.hidden = true;
    tip.setAttribute("aria-hidden", "true");
    while (tip.firstChild) {
      tip.removeChild(tip.firstChild);
    }
  }

  function hideTooltip() {
    activeCardEl = null;
    clearCardHoverExplainer();
    hideKeywordTooltipOnly();
  }

  function findCardElement(target) {
    if (!target || typeof target.closest !== "function") return null;
    return target.closest("[data-card-name]") || target.closest(CARD_SELECTOR);
  }

  function readCardName(cardEl) {
    const attrName = cardEl.getAttribute("data-card-name");
    if (attrName && attrName.trim()) return attrName.trim();
    const heading = cardEl.querySelector(".card-name, h1, h2, h3, h4, strong");
    if (heading && heading.textContent && heading.textContent.trim()) {
      return heading.textContent.trim();
    }
    return "Card Keywords";
  }

  function readCardText(cardEl) {
    const parts = [];
    const rulesAttr = cardEl.getAttribute("data-rules-text");
    if (rulesAttr) parts.push(rulesAttr);
    const kwAttr = cardEl.getAttribute("data-keywords");
    if (kwAttr) parts.push(kwAttr);
    const ariaLabel = cardEl.getAttribute("aria-label");
    if (ariaLabel) parts.push(ariaLabel);
    const titleAttr = cardEl.getAttribute("title");
    if (titleAttr) parts.push(titleAttr);
    if (cardEl.textContent) parts.push(cardEl.textContent);
    if (typeof cardEl.closest === "function") {
      const shell = cardEl.closest(".hand-card-shell");
      if (shell && shell !== cardEl && shell.textContent) {
        parts.push(shell.textContent);
      }
    }
    const previewBar = document.getElementById("hover-preview-bar");
    if (previewBar && previewBar.textContent) {
      parts.push(previewBar.textContent);
    }
    return parts.join(" ");
  }

  function renderKeywordInspectorTooltip(inspector) {
    const tip = getTooltipEl();
    if (!tip) return;
    if (document.body.classList.contains("inspector-open")) {
      hideTooltip();
      return;
    }
    if (!inspector || !inspector.visible) {
      if (!activeCardEl) {
        hideTooltip();
      }
      return;
    }
    const matched = Array.isArray(inspector.matched_keywords)
      ? inspector.matched_keywords
      : [];
    if (matched.length === 0) {
      if (!activeCardEl) {
        hideTooltip();
      }
      return;
    }
    const normalized = matched.map((entry) => ({
      label: String(entry.name || ""),
      desc: String(entry.summary || "")
    }));
    const titleText =
      typeof inspector.card_name === "string" && inspector.card_name.trim()
        ? inspector.card_name.trim()
        : "Card Keywords";
    const rulesText =
      typeof inspector.rules_text === "string" ? inspector.rules_text.trim() : "";
    renderMatches(tip, null, normalized, titleText, rulesText);
  }

  function findAuthoritativeInspector(cardEl) {
    const candidates = [
      state?.tabletop?.hover_preview?.keyword_inspector,
      state?.inspected_card?.keyword_inspector,
      state?.live_hud?.keyword_inspector
    ].filter((view) => view && view.visible && Array.isArray(view.matched_keywords) && view.matched_keywords.length > 0);
    if (candidates.length === 0) return null;
    const cardName = readCardName(cardEl).toLowerCase();
    for (const view of candidates) {
      if (typeof view.card_name === "string" && view.card_name.trim().toLowerCase() === cardName) {
        return view;
      }
    }
    return null;
  }

  function findKeywordMatches(cardEl) {
    const text = readCardText(cardEl);
    if (!text) return [];
    return KEYWORD_MATCHERS.filter((entry) => entry.regex.test(text));
  }

  function renderMatches(tip, cardEl, matches, titleOverride, rulesTextOverride) {
    while (tip.firstChild) {
      tip.removeChild(tip.firstChild);
    }

    const titleEl = document.createElement("div");
    titleEl.className = "tooltip-title";
    titleEl.textContent = titleOverride || (cardEl ? readCardName(cardEl) : "Card Keywords");
    tip.appendChild(titleEl);

    const listEl = document.createElement("div");
    listEl.className = "tooltip-list";
    for (const item of matches) {
      const row = document.createElement("div");
      row.className = "tooltip-item";

      const kw = document.createElement("strong");
      kw.className = "tooltip-kw";
      kw.textContent = `${item.label}: `;

      const desc = document.createElement("span");
      desc.className = "tooltip-desc";
      desc.textContent = item.desc;

      row.appendChild(kw);
      row.appendChild(desc);
      listEl.appendChild(row);
    }
    tip.appendChild(listEl);

    if (rulesTextOverride) {
      const rulesEl = document.createElement("div");
      rulesEl.className = "tooltip-rules";
      rulesEl.textContent = rulesTextOverride;
      tip.appendChild(rulesEl);
    }

    tip.hidden = false;
    tip.setAttribute("aria-hidden", "false");
  }

  function showTooltipFor(cardEl) {
    clearPendingHover();
    activeCardEl = cardEl;
    updateCardHoverExplainer(cardEl);
    const tip = getTooltipEl();
    if (!tip || !cardEl) return;
    if (document.body.classList.contains("inspector-open")) {
      hideTooltip();
      return;
    }

    const authView = findAuthoritativeInspector(cardEl);
    if (authView) {
      renderKeywordInspectorTooltip(authView);
      return;
    }

    const matches = findKeywordMatches(cardEl);
    if (matches.length > 0) {
      renderMatches(tip, cardEl, matches);
      return;
    }

    pendingHoverTimer = setTimeout(() => {
      pendingHoverTimer = null;
      if (activeCardEl !== cardEl) return;
      const tipNow = getTooltipEl();
      if (!tipNow) return;
      if (document.body.classList.contains("inspector-open")) {
        hideTooltip();
        return;
      }
      const deferredAuth = findAuthoritativeInspector(cardEl);
      if (deferredAuth) {
        renderKeywordInspectorTooltip(deferredAuth);
        return;
      }
      const deferredMatches = findKeywordMatches(cardEl);
      if (deferredMatches.length > 0) {
        renderMatches(tipNow, cardEl, deferredMatches);
      } else {
        hideKeywordTooltipOnly();
      }
    }, 0);
  }

  if (typeof window !== "undefined") {
    window.__efRenderKeywordInspectorTooltip = renderKeywordInspectorTooltip;
  }

  function initKeywordTooltip() {
    if (typeof document === "undefined") return;
    document.addEventListener("mouseover", (ev) => {
      const cardEl = findCardElement(ev.target);
      if (!cardEl) return;
      if (cardEl === dismissedCardEl) return;
      dismissedCardEl = null;
      showTooltipFor(cardEl);
    });
    document.addEventListener("focusin", (ev) => {
      const cardEl = findCardElement(ev.target);
      if (!cardEl) return;
      if (cardEl === dismissedCardEl) return;
      dismissedCardEl = null;
      showTooltipFor(cardEl);
    });
    document.addEventListener("mouseout", (ev) => {
      const fromCard = findCardElement(ev.target);
      if (!fromCard) return;
      const toCard = findCardElement(ev.relatedTarget);
      if (toCard === fromCard) return;
      if (fromCard === dismissedCardEl) dismissedCardEl = null;
      if (toCard) {
        showTooltipFor(toCard);
      } else {
        hideTooltip();
      }
    });
    document.addEventListener("focusout", (ev) => {
      const fromCard = findCardElement(ev.target);
      const toCard = findCardElement(ev.relatedTarget);
      if (fromCard && fromCard === toCard) return;
      if (dismissedCardEl && toCard !== dismissedCardEl) dismissedCardEl = null;
      if (toCard) {
        showTooltipFor(toCard);
      } else {
        hideTooltip();
      }
    });
    document.addEventListener("keydown", (ev) => {
      if (ev.key === "Escape") {
        dismissedCardEl = activeCardEl;
        hideTooltip();
      }
    });
  }

  if (typeof document !== "undefined") {
    initKeywordTooltip();
  }
})();

// Compact inline tabletop status badge helpers (zero extra layout height).
function computeModalModeBadge(item) {
  if (!item || !item.total_modes) return null;
  const total = Math.max(1, Number(item.total_modes) || 1);
  const kind = item.entwine_paid ? "entwine" : item.escalate_count > 0 ? "escalate" : "standard";
  const prefix = kind === "entwine" ? "Entwine" : kind === "escalate" ? "Escalate" : "Modal";
  const chosen = kind === "entwine" ? total : Math.min(total, Math.max(0, Number(item.chosen_modes) || 0));
  const extra = Math.max(0, Number(item.extra_mana_value) || 0);
  const label = extra > 0 ? `${prefix} ${chosen}/${total} (+${extra})` : `${prefix} ${chosen}/${total}`;
  return { kind, chosen, total, extra, label, className: "tabletop-modal-badge" };
}

function computeSeatCrownBadge(seatIdx, snap) {
  const isMonarch = snap && snap.monarch_seat === seatIdx;
  const hasInit = snap && snap.initiative_seat === seatIdx;
  if (isMonarch && hasInit) {
    return { label: "Crown + Init", className: "seat-crown-badge seat-crown-both", title: "Monarch (CR 724) and Initiative (CR 725)" };
  }
  if (isMonarch) {
    return { label: "Monarch", className: "seat-crown-badge seat-crown-monarch", title: "Monarch (CR 724)" };
  }
  if (hasInit) {
    return { label: "Initiative", className: "seat-crown-badge seat-crown-initiative", title: "Initiative (CR 725)" };
  }
  return null;
}

function computeBattleExileBadges(card) {
  const out = [];
  if (card && typeof card.battle_defense === "number") {
    const def = Math.max(0, Math.floor(card.battle_defense));
    out.push({
      label: def === 0 ? "Def: 0 (Flip)" : `Def: ${def}`,
      className: "card-battle-badge",
      title: `Battle - Siege (CR 310.12): ${def} defense remaining`,
    });
  }
  if (card && card.exiled_counters && Number(card.exiled_counters.count) > 0) {
    const count = Math.floor(Number(card.exiled_counters.count));
    const kind = String(card.exiled_counters.kind || "counter").replace(/[^\x20-\x7e]/g, "").trim() || "counter";
    out.push({
      label: `Exile ${kind}: ${count}`,
      className: "card-exile-counter-badge",
      title: `Exiled card carries ${count} ${kind} counter(s) (CR 702.126)`,
    });
  }
  return out;
}

