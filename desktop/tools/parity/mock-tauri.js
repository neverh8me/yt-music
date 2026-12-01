// Fake backend with made-up artists (README screenshots and the native parity check); not shipped.
// desktop/src/mock.rs holds the same data for the native UI.
const COLORS = [['#ff7a59', '#5b8cff'], ['#3ddc97', '#ff5c74'], ['#9e73ff', '#ffb547'], ['#22c1c3', '#fdbb2d'], ['#ff5ea8', '#5b6cff'], ['#43e97b', '#38f9d7'], ['#f857a6', '#ff5858'], ['#4facfe', '#00f2fe'], ['#fa709a', '#fee140'], ['#30cfd0', '#330867'], ['#a18cd1', '#fbc2eb'], ['#f6d365', '#fda085']];
const cover = (i) => {
  const [a, b] = COLORS[i % COLORS.length];
  const svg = `<svg xmlns="http://www.w3.org/2000/svg" width="544" height="544"><defs><linearGradient id="g" x1="0" y1="0" x2="1" y2="1"><stop offset="0" stop-color="${a}"/><stop offset="1" stop-color="${b}"/></linearGradient></defs><rect width="544" height="544" fill="url(#g)"/><circle cx="${140 + (i * 53) % 260}" cy="${160 + (i * 37) % 220}" r="${90 + (i * 17) % 80}" fill="#fff" fill-opacity=".14"/></svg>`;
  return 'data:image/svg+xml;base64,' + btoa(svg);
};
const ARTISTS = ['Nova Lane', 'The Hollow Pines', 'Mira Vale', 'Echo Park Kids', 'Juno Reyes', 'Static Bloom'];
const A = (i) => ({ id: 'ar' + (i % ARTISTS.length), name: ARTISTS[i % ARTISTS.length] });
const TITLES = ['Neon Afterglow', 'Midnight Shift', 'Without You', 'Paper Planes', 'Glass Houses', 'Slow Burn', 'Coastline', 'Northern Lights', 'Golden Hour', 'Second Wind', 'Velvet Sky', 'Low Tide', 'Wildfire', 'Satellites', 'Polaroid', 'Heartbeat City', 'After Rain', 'Echoes', 'Daydream', 'Firefly', 'Blue Hour', 'Runaway', 'Gravity', 'Moonlit'];
const tr = (i) => ({ id: 'tr' + i, title: TITLES[i % TITLES.length], artists: [A(i)], album: { id: 'al' + (i % 6), name: TITLES[(i + 5) % TITLES.length] }, duration: 160 + (i * 23) % 110, cover: cover(i), plays: 1200000 + i * 734211 });
const tracks = (from, n) => Array.from({ length: n }, (_, k) => tr(from + k));
const album = (i) => ({ id: 'al' + i, title: TITLES[(i + 5) % TITLES.length], artists: [A(i)], year: 2026 - (i % 4), cover: cover(i + 3), kind: i % 3 ? 'album' : 'single' });
const artist = (i) => ({ id: 'ar' + i, name: ARTISTS[i % ARTISTS.length], cover: cover(i + 7), subscribers: 2400000 - i * 310000 });
const playlist = (i, title) => ({ id: 'pl' + i, title, author: 'YouTube Music', cover: cover(i + 9), count: 40 + i * 7 });
const now = tr(0);
const snap = { items: tracks(0, 12).map((t, k) => ({ uid: k + 1, track: t })), index: 0, current: { uid: 1, track: now }, shuffle: false, repeat: 'off', autoplay: true, context: { kind: 'mix', id: null, title: 'Your Mix' }, play_seq: 1 };
const sec = (title, extra) => ({ title, param: null, tracks: [], albums: [], playlists: [], artists: [], ...extra });
const LYRICS = ['City lights are fading out', 'We were running through the rain', 'Every sign was pointing north', 'But we never knew the way', '', 'Hold on to the afterglow', 'Neon in the morning sky', 'If the night is all we know', 'We will burn until we fly', '', 'Paper hearts and borrowed time', 'Echoes on an empty street', 'Every word you left behind', 'Plays again on my repeat'];
const R = {
  stream_base: '',
  get_settings: { logged_in: true, account_name: 'Alex', account_avatar: null, google_login_supported: true, web_player_supported: true, web_player: true, ytdlp_supported: true, ytdlp: 'yt-dlp 2026.11.01', download_quality: 'opus', chart_region: 'auto', detected_region: 'UA', notify_tracks: true, discord_presence: false, discord_available: true, global_hotkeys: true, hotkeys_supported: true, download_dir: 'C:\\Users\\Alex\\AppData\\Roaming\\YT Music\\offline' },
  liked_tracks: tracks(2, 14), liked_ids: tracks(2, 14).map((x) => x.id),
  list_playlists: [{ id: 1, name: 'Night Drive', count: 24, cover: cover(4) }, { id: 2, name: 'Morning Run', count: 18, cover: cover(2) }],
  remote_playlists: [playlist(1, 'Daily Mix'), playlist(2, 'Chill Mornings')],
  downloaded_ids: ['tr1', 'tr3', 'tr6'], list_downloads: [],
  player_state: snap, get_history: tracks(10, 10),
  home: { sections: [
    sec('your_mix', { tracks: tracks(0, 20) }),
    sec('artist_mix', { param: 'Nova Lane', tracks: tracks(6, 20) }),
    sec('artist_mix', { param: 'Mira Vale', tracks: tracks(2, 20) }),
    sec('artist_mix', { param: 'The Hollow Pines', tracks: tracks(1, 20) }),
    sec('rediscover', { tracks: tracks(9, 10) }),
    sec('more_like', { param: 'Nova Lane', artists: [1, 2, 3, 4, 5].map(artist) }),
    sec('your_artists', { albums: [0, 1, 2, 3, 4, 5].map(album) }),
  ] },
  get_album: () => ({ ...album(1), description: null, tracks: tracks(3, 11).map((t) => ({ ...t, artists: [A(1)], cover: cover(4) })) }),
  get_artist: () => ({ ...artist(0), cover: cover(7), description: 'Dream-pop from nowhere in particular.', tracks: tracks(0, 5).map((t) => ({ ...t, artists: [A(0)] })), albums: [0, 1, 2, 3].map(album), singles: [4, 5].map(album), playlists: [], similar: [1, 2, 3, 4, 5].map(artist) }),
  search: () => ({ tracks: tracks(0, 12), albums: [0, 1, 2, 3].map(album), artists: [0, 1, 2].map(artist), playlists: [playlist(3, 'Neon Nights'), playlist(4, 'Synthwave Essentials')] }),
  search_suggestions: [],
  get_lyrics: { synced: LYRICS.map((text, i) => ({ t: i * 3800, text })), plain: null, source: 'LRCLIB', instrumental: false },
  cover_color: '#7a3cff', sleep_timer_state: { remaining_s: null, end_of_track: false },
  stream_quality: { codec: 'Opus', kbps: 160, offline: false },
  sync_account: { liked: 14, playlists: 2 }, webplayer_load: false,
};
// ?phone: look like the Android app (no window buttons)
if (location.search.includes('phone')) window.AndroidMedia = { update() {}, stop() {} };
window.__TAURI__ = {
  core: { invoke: async (cmd) => { const v = R[cmd]; return typeof v === 'function' ? v() : v ?? null; } },
  event: { listen: async () => () => {} },
  window: { getCurrentWindow: () => ({ isMaximized: async () => false, onResized: async () => {}, minimize() {}, toggleMaximize() {}, close() {} }) },
};
try { localStorage.clear(); localStorage.setItem('volume', '0.7'); } catch { /* ignore */ }

// What to show: #home, #lyrics, #album, #artist, #search
const wait = (ms) => new Promise((r) => setTimeout(r, ms));
window.addEventListener('load', async () => {
  // screenshots: no half-finished transitions
  const st = document.createElement('style'); st.textContent = '*, *::before, *::after { transition: none !important; animation: none !important; }'; document.head.appendChild(st);
  document.documentElement.dataset.motion = 'reduce'; // the cover's fly-in would be caught mid-way
  await wait(700);
  const page = location.hash.slice(1) || 'home';
  const click = (sel) => document.querySelector(sel)?.click();
  const goTo = (view, id) => { const a = document.createElement('a'); a.dataset.go = view; a.dataset.id = id; document.body.appendChild(a); a.click(); a.remove(); };
  if (page === 'lyrics') { click('#cap-open'); await wait(500); click('.side-tab[data-side="lyrics"]'); }
  if (page === 'album') goTo('album', 'al1');
  if (page === 'artist') goTo('artist', 'ar0');
  if (page === 'search') {
    const s = document.getElementById('search-input');
    s.value = 'neon'; s.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true }));
  }
  await wait(900);
  document.body.dataset.shot = 'ready';
});
