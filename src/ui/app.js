// takefive: the page talks only to the device. The state arrives over
// server-sent events; stations, stop and power go out as POST requests.
"use strict";

const SOURCES = {
  pibuz: "Qobuz",
  soloist: "Spotify",
  airplay: "AirPlay",
  webradio: "Webradio",
};

const $ = (id) => document.getElementById(id);
let stations = [];
let last = null;

// The kiosk opens the page on the device itself; phones come by name.
const KIOSK = ["localhost", "127.0.0.1", "[::1]"].includes(location.hostname);

// Calm colours: stations spread around the colour wheel by their place in
// the list (golden angle), the app sources each with their own.
const SOURCE_HUES = { pibuz: 200, soloist: 140, airplay: 260, webradio: 20 };

function colour(h) {
  return `hsl(${Math.round(h) % 360}, 38%, 30%)`;
}

function stationColour(id) {
  return colour(20 + id * 137.5);
}

function text(id, value) {
  $(id).textContent = value || "";
}

async function post(path) {
  const r = await fetch(path, { method: "POST" });
  if (!r.ok) throw new Error(`${path}: ${r.status}`);
}

function renderStations() {
  const box = $("stations");
  box.replaceChildren();
  stations.forEach((s) => {
    const b = document.createElement("button");
    b.className = "station";
    b.textContent = s.name;
    b.style.background = stationColour(s.id);
    b.dataset.id = s.id;
    b.addEventListener("click", () => {
      post(`/api/webradio/play/${s.id}`).catch(showError);
    });
    box.append(b);
  });
  $("radio").hidden = stations.length === 0;
  if (last) render(last);
}

function render(state) {
  last = state;
  if (state.name) document.title = state.name;
  // Idle: nothing plays. The core keeps the last active source after a
  // stop, so "active" alone does not tell.
  const idle = !state.playing || state.playing.length === 0;
  const active = idle ? null : state.active;
  const now = idle ? null : state.now;
  const radio = active === "webradio" ? state.webradio : null;

  text("source", active ? SOURCES[active] || active : "");
  if (radio) {
    text("title", radio.name || "Webradio");
    text("artist", radio.title);
    text("album", "");
  } else if (now) {
    text("title", now.title || SOURCES[now.source]);
    text("artist", now.artist);
    text("album", now.album);
  } else if (active) {
    text("title", SOURCES[active]);
    text("artist", "");
    text("album", "");
  } else {
    text("title", "Es läuft nichts");
    const radioHint = stations.length ? ", oder unten einen Sender antippen" : "";
    text("artist", `In Qobuz, Spotify oder AirPlay „${state.name}“ als Ausgabe wählen${radioHint}.`);
    text("album", KIOSK && state.url ? `Am Handy: ${state.url.replace(/^http:\/\/|\/$/g, "")}` : "");
  }
  $("artist").classList.toggle("hint", idle);
  // The name stays in one piece when the line wraps.
  const apps = $("apps");
  if (state.name && apps.dataset.name !== state.name) {
    const name = document.createElement("span");
    name.className = "nowrap";
    name.textContent = state.name;
    apps.replaceChildren("Qobuz Connect · Spotify Connect · AirPlay: ", name);
    apps.dataset.name = state.name;
  }

  // In the kiosk, while nothing plays: the QR code to the web UI.
  sleeping(KIOSK && state.asleep);

  const showQr = KIOSK && idle && state.url;
  if (showQr && !$("qr").getAttribute("src")) $("qr").src = "/api/qr.svg";
  $("qr").hidden = !showQr;

  // The tile with the station or source always lies underneath; the cover,
  // if there is one, covers it once it has loaded.
  const label = radio ? radio.name || "Webradio" : SOURCES[active] || "takefive";
  text("tile", label);
  let bg = "";
  if (radio && radio.station !== null) bg = stationColour(radio.station);
  else if (active) bg = colour(SOURCE_HUES[active] || 0);
  $("tile").style.background = bg;
  const img = $("cover");
  const cover = now && now.cover;
  if (!cover) {
    img.hidden = true;
    img.removeAttribute("src");
  } else if (img.getAttribute("src") !== cover) {
    img.hidden = true;
    img.src = cover;
  }

  // Stop works for every source: the core pauses it and parks its stream.
  $("stop").hidden = !active;
  const on = radio && radio.station;
  document.querySelectorAll(".station").forEach((b) => {
    b.classList.toggle("on", radio !== null && String(on) === b.dataset.id);
  });
  if (!state.dac) {
    text("status", "Verstärker aus");
  } else {
    text("status", "");
  }
}

// The display sleeps (kiosk only). The layer stays a moment after waking,
// so that the end of the waking touch lands on it and not on a button.
let wakeTimer = null;
function sleeping(asleep) {
  clearTimeout(wakeTimer);
  if (asleep) $("wake").hidden = false;
  else if (!$("wake").hidden) wakeTimer = setTimeout(() => ($("wake").hidden = true), 600);
}

// Touches on the kiosk wake the display and count as activity, at most
// every 20 s while awake.
let lastWake = 0;
function wake() {
  const t = Date.now();
  if (t - lastWake < 20000 && $("wake").hidden) return;
  lastWake = t;
  post("/api/wake").catch(() => {});
}
if (KIOSK) {
  $("wake").addEventListener("pointerdown", (e) => {
    e.preventDefault();
    e.stopPropagation();
    lastWake = 0;
    wake();
  });
  document.addEventListener("pointerdown", wake, { capture: true, passive: true });
}

function showError(e) {
  text("status", "Das hat nicht geklappt");
  console.warn(e);
}

// Show the cover once it is there; if it fails, the tile stays.
$("cover").addEventListener("load", () => {
  $("cover").hidden = false;
});
$("cover").addEventListener("error", () => {
  $("cover").hidden = true;
});

$("stop").addEventListener("click", () => {
  post("/api/stop").catch(showError);
});

// Power: choose, then confirm.
const QUESTIONS = {
  off: "Wirklich ausschalten?",
  reboot: "Wirklich neu starten?",
};
let chosen = null;

function dialog(open) {
  $("dialog").hidden = !open;
  $("choices").hidden = false;
  $("confirm").hidden = true;
  text("question", "Ausschalten oder neu starten?");
  chosen = null;
}

$("power").addEventListener("click", () => dialog(true));
$("choices").addEventListener("click", (e) => {
  const action = e.target.dataset && e.target.dataset.action;
  if (!action) return;
  if (action === "cancel") return dialog(false);
  chosen = action;
  text("question", QUESTIONS[action]);
  $("choices").hidden = true;
  $("confirm").hidden = false;
});
$("no").addEventListener("click", () => dialog(false));
$("yes").addEventListener("click", () => {
  const action = chosen;
  dialog(false);
  post(`/api/power/${action}`)
    .then(() => {
      text("status", action === "off" ? "Fährt herunter …" : "Startet neu …");
    })
    .catch(showError);
});
$("dialog").addEventListener("click", (e) => {
  if (e.target === $("dialog")) dialog(false);
});

// The device's name in the tab until the state brings it.
document.title = location.hostname.replace(/\.local\.?$/, "") || "takefive";

fetch("/api/stations")
  .then((r) => r.json())
  .then((list) => {
    stations = list;
    renderStations();
  })
  .catch(showError);

const events = new EventSource("/api/events");
events.addEventListener("state", (e) => render(JSON.parse(e.data)));
events.addEventListener("error", () => text("status", "Verbindung unterbrochen …"));
events.addEventListener("open", () => last && render(last));
