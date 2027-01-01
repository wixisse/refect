/* Refect site — paper, ink & sound. No dependencies. */
(() => {
  'use strict';
  const $ = (sel, el = document) => el.querySelector(sel);
  const $$ = (sel, el = document) => Array.from(el.querySelectorAll(sel));
  const root = document.documentElement;
  const motionQuery = window.matchMedia('(prefers-reduced-motion: reduce)');
  let reduced = motionQuery.matches;
  motionQuery.addEventListener?.('change', (event) => { reduced = event.matches; if (reduced) revealAll(); });
  const clamp = (v, a, b) => Math.min(b, Math.max(a, v));
  const SVG_NS = 'http://www.w3.org/2000/svg';
  const cssVar = (name) => getComputedStyle(root).getPropertyValue(name).trim();
  const hexToRgb = (hex) => {
    let h = (hex || '').replace('#', '').trim();
    if (h.length === 3) h = h.split('').map((c) => c + c).join('');
    if (h.length !== 6) return { r: 18, g: 18, b: 20 };
    return { r: parseInt(h.slice(0, 2), 16), g: parseInt(h.slice(2, 4), 16), b: parseInt(h.slice(4, 6), 16) };
  };
  const rgba = (c, a) => `rgba(${c.r},${c.g},${c.b},${a})`;
  const fmtGain = (n) => {
    const v = Math.round(n * 10) / 10;
    if (v === 0) return '0.0';
    return (v < 0 ? '−' : '+') + Math.abs(v).toFixed(1);
  };
  const pad3 = (n) => String(n).padStart(3, '0');

  /* ── Toast ─────────────────────────────────────────────── */
  const toastEl = $('#toast');
  let toastTimer = 0;
  function toast(message) {
    if (!toastEl) return;
    toastEl.textContent = message;
    toastEl.classList.add('is-on');
    clearTimeout(toastTimer);
    toastTimer = setTimeout(() => toastEl.classList.remove('is-on'), 2200);
  }

  /* ── Dotted Refect mark ────────────────────────────────── */
  /* Refect's mark: four dotted equalizer columns, bottom aligned (3, 5, 4, 6 dots). */
  const MARK_COLS = [3, 5, 4, 6];
  function drawMark(canvas, color) {
    if (!canvas || typeof canvas.getContext !== "function") return;
    const ctx = canvas.getContext("2d");
    if (!ctx) return;
    const w = canvas.width, h = canvas.height;
    ctx.clearRect(0, 0, w, h);
    const gapRatio = 0.7;
    const pad = Math.min(w, h) * 0.055;
    const cell = Math.min((w - pad * 2) / (4 + gapRatio * 3), (h - pad * 2) / (6 + gapRatio * 5));
    const gap = cell * gapRatio;
    const totalW = cell * 4 + gap * 3, totalH = cell * 6 + gap * 5;
    const x0 = (w - totalW) / 2, y0 = (h - totalH) / 2;
    ctx.fillStyle = color || getComputedStyle(canvas).color || "#121214";
    for (let c = 0; c < 4; c++) {
      for (let r = 0; r < MARK_COLS[c]; r++) {
        const x = x0 + c * (cell + gap);
        const y = y0 + (6 - 1 - r) * (cell + gap);
        ctx.beginPath();
        if (ctx.roundRect) ctx.roundRect(x, y, cell, cell, cell * 0.29); else ctx.rect(x, y, cell, cell);
        ctx.fill();
      }
    }
  }
  function refreshMarks() {
    const fg = cssVar("--fg") || "#121214";
    drawMark($("#brand-mark"), fg);
  }

  /* ── Theme toggle ──────────────────────────────────────── */
  const themeToggle = $('#theme-toggle');
  function readStoredTheme() {
    try {
      const saved = localStorage.getItem('refect-theme');
      return saved === 'ink' || saved === 'paper' ? saved : null;
    } catch (_) { return null; }
  }
  function syncThemeUi(theme) {
    const ink = theme === 'ink';
    const label = ink ? 'Switch to paper mode' : 'Switch to ink mode';
    if (themeToggle) { themeToggle.setAttribute('aria-label', label); themeToggle.title = label; }
    document.querySelector('meta[name="theme-color"]')?.setAttribute('content', ink ? '#121214' : '#f2f0eb');
  }
  function setTheme(theme, persist = true) {
    theme = theme === 'ink' ? 'ink' : 'paper';
    root.dataset.theme = theme;
    if (persist) { try { localStorage.setItem('refect-theme', theme); } catch (_) { /* private mode */ } }
    syncThemeUi(theme);
    refreshMarks();
    syncDotColors();
  }
  const initialTheme = readStoredTheme() === 'ink' ? 'ink' : 'paper';
  if (initialTheme === 'ink') root.dataset.theme = 'ink';
  syncThemeUi(initialTheme);
  themeToggle?.addEventListener('click', () => setTheme(root.dataset.theme === 'ink' ? 'paper' : 'ink', true));
  refreshMarks();

  /* ── Header, menu, scroll progress ─────────────────────── */
  const header = $('#site-header');
  const progress = $('#scroll-progress');
  const menuButton = $('#menu-toggle');
  const mobileNav = $('#mobile-nav');
  function closeMenu() {
    if (!menuButton || !mobileNav) return;
    menuButton.setAttribute('aria-expanded', 'false');
    mobileNav.hidden = true;
  }
  menuButton?.addEventListener('click', () => {
    const open = menuButton.getAttribute('aria-expanded') === 'true';
    menuButton.setAttribute('aria-expanded', String(!open));
    if (mobileNav) mobileNav.hidden = open;
  });
  $$('#mobile-nav a').forEach((a) => a.addEventListener('click', closeMenu));
  document.addEventListener('keydown', (e) => { if (e.key === 'Escape') closeMenu(); });
  function onScroll() {
    header?.classList.toggle('is-scrolled', window.scrollY > 8);
    if (progress) {
      const max = document.documentElement.scrollHeight - window.innerHeight;
      progress.style.transform = `scaleX(${max > 0 ? clamp(window.scrollY / max, 0, 1) : 0})`;
    }
  }
  window.addEventListener('scroll', onScroll, { passive: true });
  window.addEventListener('resize', onScroll, { passive: true });
  onScroll();

  /* ── Reveal on scroll ──────────────────────────────────── */
  const reveals = $$('.reveal');
  let revealObserver = null;
  function revealAll() { reveals.forEach((el) => el.classList.add('in')); }
  if ('IntersectionObserver' in window && !reduced) {
    revealObserver = new IntersectionObserver((entries) => {
      entries.forEach((entry) => {
        if (entry.isIntersecting) { entry.target.classList.add('in'); revealObserver.unobserve(entry.target); }
      });
    }, { rootMargin: '0px 0px -7% 0px', threshold: 0.08 });
    reveals.forEach((el) => revealObserver.observe(el));
  } else {
    revealAll();
  }

  /* ── Hero dot field ────────────────────────────────────── */
  const dotCanvas = $('#dotfield');
  const hero = $('.hero');
  let dotCtx = null, dotW = 0, dotH = 0, dotDpr = 1, dotFg = { r: 18, g: 18, b: 20 }, dotRaf = 0, dotsVisible = true, dotStart = performance.now();
  const pointer = { x: -9999, y: -9999, active: false, u: 0.5 };
  function syncDotColors() { dotFg = hexToRgb(cssVar('--fg') || '#121214'); }
  syncDotColors();
  function resizeDots() {
    if (!dotCanvas || !hero) return;
    const rect = hero.getBoundingClientRect();
    dotDpr = Math.min(2, window.devicePixelRatio || 1);
    dotW = Math.max(1, rect.width); dotH = Math.max(1, rect.height);
    dotCanvas.width = Math.round(dotW * dotDpr); dotCanvas.height = Math.round(dotH * dotDpr);
    dotCanvas.style.width = dotW + 'px'; dotCanvas.style.height = dotH + 'px';
    dotCtx = dotCanvas.getContext('2d');
    dotCtx?.setTransform(dotDpr, 0, 0, dotDpr, 0, 0);
  }
  function drawDots(timeMs) {
    if (!dotCtx) return;
    const t = reduced ? 0 : (timeMs - dotStart) / 1000;
    const step = 26, radius = 1.35;
    const cols = Math.ceil(dotW / step) + 1, rows = Math.ceil(dotH / step) + 1;
    dotCtx.clearRect(0, 0, dotW, dotH);
    const amber = { r: 255, g: 159, b: 10 };
    for (let c = 0; c < cols; c++) {
      const x = c * step + 13;
      const u = x / Math.max(1, dotW);
      const wave = 0.17 + 0.25 * (0.5 + 0.5 * Math.sin(u * 9.2 + t * 0.85)) + 0.13 * (0.5 + 0.5 * Math.sin(u * 21.5 - t * 1.25 + 1.3));
      let boost = 0;
      if (pointer.active) { const du = u - pointer.u; boost = Math.exp(-(du * du) / 0.018) * 0.16; }
      const height = clamp(wave + boost, 0.12, 0.74);
      const activeRows = height * rows;
      for (let r = 0; r < rows; r++) {
        const y = r * step + 13;
        const fromBottom = (rows - 1 - r) + 0.5;
        const inActive = fromBottom <= activeRows;
        const dx = x - pointer.x, dy = y - pointer.y;
        const near = pointer.active ? Math.exp(-(dx * dx + dy * dy) / 15000) : 0;
        const isCap = inActive && fromBottom > activeRows - 0.95;
        let r0 = radius, alpha = 0.105, color = dotFg;
        if (inActive) { alpha = 0.22; r0 = 1.65; }
        if (isCap) { alpha = 0.9; r0 = 2.55; color = amber; }
        if (near > 0.08) {
          const mix = clamp(near * 1.4, 0, 1);
          r0 = Math.max(r0, 1.2 + 1.7 * near);
          alpha = Math.max(alpha, 0.16 + 0.6 * near);
          color = { r: dotFg.r + (amber.r - dotFg.r) * mix, g: dotFg.g + (amber.g - dotFg.g) * mix, b: dotFg.b + (amber.b - dotFg.b) * mix };
        }
        dotCtx.fillStyle = rgba(color, clamp(alpha, 0, 0.95));
        dotCtx.beginPath();
        dotCtx.roundRect ? dotCtx.roundRect(x - r0, y - r0, r0 * 2, r0 * 2, r0 * 0.55) : dotCtx.fillRect(x - r0, y - r0, r0 * 2, r0 * 2);
        dotCtx.fill();
      }
    }
  }
  function dotLoop(now) {
    if (!dotsVisible) { dotRaf = 0; return; }
    drawDots(now);
    if (reduced) { dotRaf = 0; return; }
    dotRaf = requestAnimationFrame(dotLoop);
  }
  function startDots() { if (!dotRaf && dotsVisible && dotCtx) dotRaf = requestAnimationFrame(dotLoop); }
  hero?.addEventListener('pointermove', (e) => {
    const rect = hero.getBoundingClientRect();
    pointer.x = e.clientX - rect.left; pointer.y = e.clientY - rect.top;
    pointer.u = clamp(pointer.x / Math.max(1, rect.width), 0, 1); pointer.active = true;
  }, { passive: true });
  hero?.addEventListener('pointerleave', () => { pointer.active = false; pointer.x = -9999; pointer.y = -9999; });
  window.addEventListener('resize', () => { resizeDots(); if (reduced) drawDots(0); }, { passive: true });
  if (dotCanvas && hero) {
    resizeDots(); drawDots(0);
    if ('IntersectionObserver' in window) {
      new IntersectionObserver((entries) => {
        dotsVisible = entries[0]?.isIntersecting ?? true;
        if (dotsVisible) startDots(); else if (dotRaf) { cancelAnimationFrame(dotRaf); dotRaf = 0; }
      }, { threshold: 0.01 }).observe(hero);
    }
    if (!reduced) startDots();
  }

  /* ── Hero EQ: curve, draggable nodes, presets & audio ──── */
  const FREQS = [32, 64, 125, 250, 500, 1000, 2000, 4000, 8000, 16000];
  const NODE_R = 6.4, Q = 1.1;
  const PRESETS = {
    flat: { name: 'Flat', preamp: 0, gains: [0, 0, 0, 0, 0, 0, 0, 0, 0, 0] },
    late: { name: 'Late Night', preamp: -4.5, gains: [-3.0, -2.0, 0.0, 2.2, 2.4, 0.6, -1.2, -2.4, -1.8, -0.4] },
    warm: { name: 'Warm', preamp: -3.5, gains: [3.5, 3.0, 1.8, 0.8, 0.0, -0.4, -0.8, -1.2, -0.6, 0.8] },
    vocal: { name: 'Vocal', preamp: -3.0, gains: [-4.0, -3.0, -1.0, 0.5, 2.0, 3.2, 3.0, 1.6, 0.2, -1.0] },
    bright: { name: 'Bright', preamp: -2.0, gains: [-1.0, -0.5, 0.0, 0.4, 0.8, 1.2, 2.0, 2.8, 3.2, 2.0] }
  };
  const eqSvg = $('#eq-svg');
  const eqNodesG = $('#eq-nodes');
  const eqGrid = $('#eq-grid');
  const eqLine = $('#eq-line');
  const eqFill = $('#eq-fill');
  const eqTip = $('#eq-tip');
  const eqPresetName = $('#eq-preset-name');
  const eqPreampVal = $('#eq-preamp-val');
  const VIEW = { w: 680, h: 320, l: 48, r: 20, t: 20, b: 36 };
  const plotW = VIEW.w - VIEW.l - VIEW.r, plotH = VIEW.h - VIEW.t - VIEW.b;
  const MAX_DB = 12;
  let gains = PRESETS.late.gains.slice();
  let activePreset = 'late';
  let activeBand = -1, draggingBand = -1;
  const nodeEls = [];
  const freqX = (f) => VIEW.l + (Math.log10(f / 20) / Math.log10(1000)) * plotW;
  const dbY = (db) => VIEW.t + ((MAX_DB - db) / (MAX_DB * 2)) * plotH;
  const yDb = (y) => clamp(((VIEW.t + plotH - y) / plotH) * (MAX_DB * 2) - MAX_DB, -MAX_DB, MAX_DB);
  function gainAt(freq) {
    let db = 0;
    for (let i = 0; i < FREQS.length; i++) {
      const oct = Math.log2(freq / FREQS[i]);
      db += gains[i] * Math.exp(-0.5 * Math.pow(oct / 0.92, 2));
    }
    return clamp(db, -MAX_DB, MAX_DB);
  }
  function buildEqGrid() {
    if (!eqGrid) return;
    const lines = [];
    [-12, -6, 0, 6, 12].forEach((db) => {
      const y = dbY(db);
      const ln = document.createElementNS(SVG_NS, 'line');
      ln.setAttribute('x1', VIEW.l); ln.setAttribute('x2', VIEW.w - VIEW.r); ln.setAttribute('y1', y); ln.setAttribute('y2', y);
      ln.setAttribute('class', 'eq-grid-line' + (db === 0 ? ' is-zero' : ''));
      eqGrid.appendChild(ln);
    });
    [50, 100, 200, 500, 1000, 2000, 5000, 10000].forEach((f) => {
      const x = freqX(f);
      const ln = document.createElementNS(SVG_NS, 'line');
      ln.setAttribute('y1', VIEW.t); ln.setAttribute('y2', VIEW.t + plotH); ln.setAttribute('x1', x); ln.setAttribute('x2', x);
      ln.setAttribute('class', 'eq-grid-vline');
      eqGrid.appendChild(ln);
    });
    const frame = document.createElementNS(SVG_NS, 'rect');
    frame.setAttribute('x', VIEW.l); frame.setAttribute('y', VIEW.t); frame.setAttribute('width', plotW); frame.setAttribute('height', plotH);
    frame.setAttribute('fill', 'none'); frame.setAttribute('stroke', 'var(--line-2)'); frame.setAttribute('stroke-width', '1.2');
    eqGrid.appendChild(frame);
  }
  function buildEqNodes() {
    if (!eqNodesG) return;
    FREQS.forEach((f, i) => {
      const c = document.createElementNS(SVG_NS, 'circle');
      c.setAttribute('r', NODE_R);
      c.setAttribute('class', 'eq-node');
      c.setAttribute('tabindex', '0');
      c.setAttribute('role', 'slider');
      c.setAttribute('aria-label', `${f >= 1000 ? f / 1000 + ' kHz' : f + ' Hz'} band`);
      c.setAttribute('aria-valuemin', '-12'); c.setAttribute('aria-valuemax', '12');
      c.dataset.index = String(i);
      eqNodesG.appendChild(c); nodeEls.push(c);
    });
  }
  function positionEqLabels() {
    const wrap = $('.eq-freq-labels');
    if (!wrap) return;
    const labels = ['20', '50', '100', '200', '500', '1k', '2k', '5k', '10k', '20k'];
    const values = [20, 50, 100, 200, 500, 1000, 2000, 5000, 10000, 20000];
    wrap.innerHTML = '';
    values.forEach((f, i) => {
      const span = document.createElement('span');
      span.textContent = labels[i];
      span.style.left = `${((VIEW.l + (Math.log10(f / 20) / Math.log10(1000)) * plotW) / VIEW.w) * 100}%`;
      wrap.appendChild(span);
    });
  }
  function renderEq() {
    if (!eqSvg || !eqLine || !eqFill) return;
    const N = 170, pts = [];
    for (let k = 0; k <= N; k++) {
      const f = 20 * Math.pow(1000, k / N);
      pts.push([freqX(f), dbY(gainAt(f))]);
    }
    eqLine.setAttribute('d', 'M' + pts.map((p) => `${p[0].toFixed(2)} ${p[1].toFixed(2)}`).join(' L '));
    eqFill.setAttribute('d', 'M' + pts.map((p) => `${p[0].toFixed(2)} ${p[1].toFixed(2)}`).join(' L ') + ` L ${(VIEW.w - VIEW.r).toFixed(2)} ${(VIEW.t + plotH).toFixed(2)} L ${VIEW.l.toFixed(2)} ${(VIEW.t + plotH).toFixed(2)} Z`);
    nodeEls.forEach((el, i) => {
      const x = freqX(FREQS[i]), y = dbY(gains[i]);
      el.setAttribute('cx', x.toFixed(2)); el.setAttribute('cy', y.toFixed(2));
      el.setAttribute('aria-valuenow', gains[i].toFixed(1));
      el.setAttribute('aria-valuetext', `${fmtGain(gains[i])} decibels`);
      el.classList.toggle('is-active', i === activeBand);
    });
    if (activeBand >= 0) showTip(activeBand);
  }
  function showTip(i) {
    if (!eqTip) return;
    eqTip.textContent = `${FREQS[i] >= 1000 ? (FREQS[i] / 1000) + ' kHz' : FREQS[i] + ' Hz'}  ·  ${fmtGain(gains[i])} dB  ·  Q ${Q}`;
    eqTip.style.left = `${(freqX(FREQS[i]) / VIEW.w) * 100}%`;
    eqTip.style.top = `${(dbY(Math.max(gains[i], -7)) / VIEW.h) * 100}%`;
    eqTip.classList.add('is-on');
  }
  function hideTip() { eqTip?.classList.remove('is-on'); }
  function applyPreset(key) {
    const p = PRESETS[key]; if (!p) return;
    activePreset = key; gains = p.gains.slice();
    if (eqPresetName) eqPresetName.textContent = p.name;
    if (eqPreampVal) eqPreampVal.textContent = p.preamp === 0 ? '0.0' : '−' + Math.abs(p.preamp).toFixed(1);
    $$('.eq-presets button').forEach((b) => b.classList.toggle('is-on', b.dataset.preset === key));
    activeBand = -1; hideTip(); renderEq(); syncAudioGains();
  }
  function svgPoint(evt) {
    const rect = eqSvg.getBoundingClientRect();
    return { x: ((evt.clientX - rect.left) / rect.width) * VIEW.w, y: ((evt.clientY - rect.top) / rect.height) * VIEW.h };
  }
  function nearestBand(pt, useY) {
    let best = -1, bestD = Infinity;
    FREQS.forEach((f, i) => {
      const dx = pt.x - freqX(f);
      const dy = useY ? pt.y - dbY(gains[i]) : 0;
      const d = Math.hypot(dx, dy * 1.4);
      if (d < bestD) { bestD = d; best = i; }
    });
    return { index: best, distance: bestD };
  }
  function updateBandFromPointer(i, pt) {
    const g = clamp(Math.round(yDb(pt.y) * 10) / 10, -MAX_DB, MAX_DB);
    if (g === gains[i]) return;
    gains[i] = g; activeBand = i; renderEq(); syncAudioGains();
  }
  eqSvg?.addEventListener('pointerdown', (evt) => {
    const pt = svgPoint(evt);
    const near = nearestBand(pt, true);
    const xNear = nearestBand(pt, false);
    const idx = (near.distance < 26 ? near.index : (xNear.distance < 30 ? xNear.index : -1));
    if (idx < 0) return;
    evt.preventDefault();
    draggingBand = idx; activeBand = idx;
    try { eqSvg.setPointerCapture(evt.pointerId); } catch (_) { /* noop */ }
    updateBandFromPointer(idx, pt); renderEq();
  });
  eqSvg?.addEventListener('pointermove', (evt) => {
    const pt = svgPoint(evt);
    if (draggingBand >= 0) { updateBandFromPointer(draggingBand, pt); return; }
    const near = nearestBand(pt, true);
    if (near.distance < 24) { if (activeBand !== near.index) { activeBand = near.index; renderEq(); } showTip(near.index); }
    else if (activeBand >= 0) { activeBand = -1; hideTip(); renderEq(); }
  });
  function endDrag(evt) {
    if (draggingBand >= 0) {
      draggingBand = -1;
      try { eqSvg.releasePointerCapture(evt.pointerId); } catch (_) { /* noop */ }
      if (evt.pointerType !== 'mouse') { activeBand = -1; hideTip(); renderEq(); }
    }
  }
  eqSvg?.addEventListener('pointerup', endDrag);
  eqSvg?.addEventListener('pointercancel', endDrag);
  eqSvg?.addEventListener('pointerleave', () => { if (draggingBand < 0) { activeBand = -1; hideTip(); renderEq(); } });
  eqNodesG?.addEventListener('keydown', (evt) => {
    const i = Number(evt.target?.dataset?.index);
    if (!Number.isInteger(i)) return;
    let delta = 0;
    if (evt.key === 'ArrowUp' || evt.key === 'ArrowRight') delta = evt.shiftKey ? 2 : 0.5;
    else if (evt.key === 'ArrowDown' || evt.key === 'ArrowLeft') delta = evt.shiftKey ? -2 : -0.5;
    else if (evt.key === 'PageUp') delta = 3;
    else if (evt.key === 'PageDown') delta = -3;
    else if (evt.key === 'Home') { evt.preventDefault(); gains[i] = 0; activeBand = i; renderEq(); syncAudioGains(); return; }
    if (!delta) return;
    evt.preventDefault();
    gains[i] = clamp(Math.round((gains[i] + delta) * 10) / 10, -MAX_DB, MAX_DB);
    activeBand = i; renderEq(); syncAudioGains();
  });
  eqNodesG?.addEventListener('focusin', (evt) => {
    const i = Number(evt.target?.dataset?.index);
    if (Number.isInteger(i)) { activeBand = i; renderEq(); }
  });
  eqNodesG?.addEventListener('focusout', () => { activeBand = -1; hideTip(); renderEq(); });
  $$('.eq-presets button').forEach((b) => b.addEventListener('click', () => applyPreset(b.dataset.preset)));
  $('#eq-reset')?.addEventListener('click', () => {
    applyPreset(activePreset || 'late');
    toast('Gains reset to preset');
  });
  buildEqGrid(); buildEqNodes(); positionEqLabels(); renderEq();

  /* ── Web Audio synth through the ten bands ─────────────── */
  const heroPlay = $('#hero-play'), heroPlayLabel = $('#hero-play-label');
  const eqMeter = $('#eq-meter');
  const meterBars = [];
  const BAR_COUNT = 22;
  if (eqMeter) {
    for (let i = 0; i < BAR_COUNT; i++) { const bar = document.createElement('i'); eqMeter.appendChild(bar); meterBars.push(bar); }
  }
  const audioState = { ctx: null, source: null, filters: [], analyser: null, data: null, playing: false };
  let meterIdleRaf = 0, meterPlayRaf = 0;
  function buildSynthBuffer(ctx) {
    const sr = ctx.sampleRate, dur = 8, N = Math.floor(sr * dur);
    const buf = ctx.createBuffer(2, N, sr);
    const left = buf.getChannelData(0), right = buf.getChannelData(1);
    const chords = [
      [146.83, 174.61, 220.0, 329.63],
      [116.54, 146.83, 174.61, 220.0],
      [130.81, 164.81, 196.0, 293.66],
      [146.83, 174.61, 220.0, 261.63]
    ];
    const melody = [
      [587.33, 698.46, 880.0, 659.25, 587.33, 440.0],
      [466.16, 587.33, 698.46, 587.33, 466.16, 349.23],
      [523.25, 659.25, 783.99, 698.46, 523.25, 392.0],
      [587.33, 739.99, 880.0, 783.99, 587.33, 440.0]
    ];
    const basses = [73.42, 58.27, 65.41, 73.42];
    const addTone = (start, length, freq, amp, pan, decay, harm, vib) => {
      const s0 = Math.floor(start * sr), n = Math.floor(length * sr);
      const gl = amp * Math.cos((pan + 1) * Math.PI / 4), gr = amp * Math.sin((pan + 1) * Math.PI / 4);
      for (let i = 0; i < n; i++) {
        const idx = (s0 + i) % N; if (idx < 0) continue;
        const t = i / sr;
        let env = Math.min(1, t / 0.012) * Math.exp(-t / decay);
        const fade = Math.min(1, (length - t) / 0.06); env *= Math.max(0, fade);
        const phase = 2 * Math.PI * (freq * t + (vib ? vib * Math.sin(t * 5.2) * 0.0025 : 0));
        const v = (Math.sin(phase) + harm * Math.sin(phase * 2 + 0.4) + harm * 0.35 * Math.sin(phase * 3)) * env;
        left[idx] += v * gl; right[idx] += v * gr;
      }
    };
    const addNoise = (start, length, amp, pan, decay, hp) => {
      const s0 = Math.floor(start * sr), n = Math.floor(length * sr);
      const gl = amp * Math.cos((pan + 1) * Math.PI / 4), gr = amp * Math.sin((pan + 1) * Math.PI / 4);
      let last = 0;
      for (let i = 0; i < n; i++) {
        const idx = (s0 + i) % N; const t = i / sr;
        const env = Math.exp(-t / decay) * Math.min(1, t / 0.002);
        const wn = Math.random() * 2 - 1; last = last + hp * (wn - last);
        const v = (wn - last) * env;
        left[idx] += v * gl; right[idx] += v * gr;
      }
    };
    const addKick = (start, amp) => {
      const s0 = Math.floor(start * sr), n = Math.floor(0.32 * sr); let phase = 0;
      for (let i = 0; i < n; i++) {
        const idx = (s0 + i) % N; const t = i / sr;
        const f = 112 * Math.exp(-t * 17) + 46;
        phase += 2 * Math.PI * f / sr;
        const v = Math.sin(phase) * Math.exp(-t / 0.095) * amp;
        left[idx] += v; right[idx] += v;
      }
    };
    for (let bar = 0; bar < 4; bar++) {
      const start = bar * 2;
      chords[bar].forEach((f, i) => {
        addTone(start, 2.15, f, 0.055, -0.55 + i * 0.32, 1.5, 0.22, false);
        addTone(start, 2.15, f * 1.004, 0.034, 0.45 - i * 0.28, 1.5, 0.15, false);
      });
      melody[bar].forEach((f, i) => addTone(start + i * 0.3333, 0.9, f, 0.105, i % 2 ? 0.3 : -0.3, 0.34, 0.3, true));
      [0, 0.5, 1.0, 1.25].forEach((beat, i) => addTone(start + beat + 0.25, 0.52, basses[bar] * (i === 3 ? 2 : 1), 0.16, 0, 0.28, 0.5, false));
      addKick(start, 0.24); addKick(start + 0.75, 0.14); addKick(start + 1.0, 0.2);
      addNoise(start + 0.5, 0.14, 0.075, 0.12, 0.05, 0.55);
      addNoise(start + 1.5, 0.14, 0.085, -0.12, 0.055, 0.55);
      for (let h = 0; h < 8; h++) addNoise(start + h * 0.25, 0.045, 0.022, h % 2 ? 0.28 : -0.28, 0.018, 0.2);
    }
    let peak = 0; for (let i = 0; i < N; i++) peak = Math.max(peak, Math.abs(left[i]), Math.abs(right[i]));
    const norm = peak > 0 ? 0.82 / peak : 1;
    for (let i = 0; i < N; i++) { left[i] *= norm; right[i] *= norm; }
    return buf;
  }
  function ensureAudio() {
    if (audioState.ctx) return true;
    const AC = window.AudioContext || window.webkitAudioContext;
    if (!AC) return false;
    const ctx = new AC();
    const filt = FREQS.map((f) => {
      const b = ctx.createBiquadFilter(); b.type = 'peaking'; b.frequency.value = f; b.Q.value = Q; b.gain.value = gains[FREQS.indexOf(f)]; return b;
    });
    const gain = ctx.createGain(); gain.gain.value = 0.85;
    const analyser = ctx.createAnalyser(); analyser.fftSize = 128; analyser.smoothingTimeConstant = 0.78;
    let node = filt[0]; // source -> band 1 -> ... -> band 10
    // Filters are chained below after source is created; build chain now:
    for (let i = 0; i < filt.length - 1; i++) filt[i].connect(filt[i + 1]);
    filt[filt.length - 1].connect(gain); gain.connect(analyser); analyser.connect(ctx.destination);
    const source = ctx.createBufferSource(); source.buffer = buildSynthBuffer(ctx); source.loop = true; source.connect(filt[0]);
    audioState.ctx = ctx; audioState.source = source; audioState.filters = filt; audioState.analyser = analyser; audioState.data = new Uint8Array(analyser.frequencyBinCount);
    return true;
  }
  function syncAudioGains() {
    if (!audioState.ctx) return;
    const t = audioState.ctx.currentTime;
    audioState.filters.forEach((f, i) => f.gain.setTargetAtTime(gains[i], t, 0.035));
  }
  function renderMeterFromAudio() {
    if (!audioState.analyser || !audioState.data) return;
    audioState.analyser.getByteFrequencyData(audioState.data);
    const n = audioState.data.length;
    for (let b = 0; b < BAR_COUNT; b++) {
      const lo = Math.floor(Math.pow(b / BAR_COUNT, 1.65) * (n - 2));
      const hi = Math.max(lo + 1, Math.floor(Math.pow((b + 1) / BAR_COUNT, 1.65) * (n - 1)));
      let sum = 0, cnt = 0;
      for (let k = lo; k < hi && k < n; k++) { sum += audioState.data[k]; cnt++; }
      const v = clamp((sum / Math.max(1, cnt)) / 190, 0.06, 1);
      const bar = meterBars[b]; if (!bar) continue;
      bar.style.height = (14 + v * 86) + '%';
      bar.classList.toggle('is-amber', v > 0.62);
    }
  }
  function meterPlayLoop() {
    if (!audioState.playing) { meterPlayRaf = 0; return; }
    renderMeterFromAudio();
    if (reduced) { meterPlayRaf = 0; return; }
    meterPlayRaf = requestAnimationFrame(meterPlayLoop);
  }
  function idleMeter(now) {
    const t = (now || performance.now()) / 1000;
    meterBars.forEach((bar, i) => {
      const h = reduced ? 0.22 + 0.15 * Math.sin(i * 0.7) ** 2 : 0.18 + 0.44 * (0.5 + 0.5 * Math.sin(t * 1.5 + i * 0.55)) * (0.45 + 0.55 * Math.abs(Math.sin(t * 0.6 + i * 0.17))) + 0.1 * Math.sin(t * 3.1 + i);
      bar.style.height = Math.round(clamp(h, 0.08, 0.95) * 100) + '%';
      bar.classList.toggle('is-amber', h > 0.64);
    });
    if (!reduced && !audioState.playing) meterIdleRaf = requestAnimationFrame(idleMeter); else meterIdleRaf = 0;
  }
  function setPlaying(next) {
    if (next) {
      if (!ensureAudio()) { toast('Web Audio isn\'t available in this browser'); return; }
      audioState.ctx.resume?.();
      try { audioState.source.start(0); } catch (_) { /* already started */ }
      audioState.playing = true; heroPlay?.setAttribute('aria-pressed', 'true');
      if (heroPlayLabel) heroPlayLabel.textContent = 'Pause the curve';
      eqMeter?.classList.add('is-live');
      if (meterIdleRaf) { cancelAnimationFrame(meterIdleRaf); meterIdleRaf = 0; }
      meterPlayLoop();
    } else {
      audioState.playing = false; heroPlay?.setAttribute('aria-pressed', 'false');
      if (heroPlayLabel) heroPlayLabel.textContent = 'Hear the curve';
      eqMeter?.classList.remove('is-live');
      audioState.ctx?.suspend?.();
      if (meterPlayRaf) { cancelAnimationFrame(meterPlayRaf); meterPlayRaf = 0; }
      if (meterIdleRaf) cancelAnimationFrame(meterIdleRaf);
      meterIdleRaf = requestAnimationFrame(idleMeter);
    }
  }
  heroPlay?.addEventListener('click', () => setPlaying(!audioState.playing));
  if (eqMeter) idleMeter(0);
  document.addEventListener('visibilitychange', () => { if (document.hidden && audioState.playing) setPlaying(false); });

  /* ── Auto-switch card ──────────────────────────────────── */
  const autoCard = $('#auto-card');
  const autoToggle = $('#auto-toggle');
  const autoLabel = $('#auto-toggle-label');
  const autoOutput = $('#auto-output-name');
  const routeSpeaker = $('#route-speaker'), routeHeadphones = $('#route-headphones');
  const routeLines = $$('.route-line');
  function setPlugged(plugged) {
    autoCard?.classList.toggle('is-plugged', plugged);
    autoToggle?.classList.toggle('is-plugged', plugged);
    autoToggle?.setAttribute('aria-pressed', String(plugged));
    if (autoLabel) autoLabel.textContent = plugged ? 'Unplug headphones' : 'Plug in headphones';
    if (autoOutput) autoOutput.textContent = plugged ? 'Sennheiser HD 650' : 'Built-in Speaker';
    routeSpeaker?.classList.toggle('is-on', !plugged);
    routeHeadphones?.classList.toggle('is-on', plugged);
    routeLines.forEach((line, i) => line.classList.toggle('is-live', i === (plugged ? 1 : 0)));
  }
  autoToggle?.addEventListener('click', () => setPlugged(!autoCard?.classList.contains('is-plugged')));
  setPlugged(false);

  /* ── A/B demo ──────────────────────────────────────────── */
  $$('.ab-switch button').forEach((btn) => btn.addEventListener('click', () => {
    $$('.ab-switch button').forEach((b) => { const on = b === btn; b.classList.toggle('is-on', on); b.setAttribute('aria-pressed', String(on)); });
    const bOn = btn.dataset.ab === 'b';
    const barA = $('#ab-bar-a'), barB = $('#ab-bar-b');
    if (barA && barB) { barA.style.width = '74%'; barB.style.width = '74%'; }
    toast(bOn ? 'B is trimmed to match A' : 'A: flat reference');
  }));

  /* ── OPRA search + count-up ────────────────────────────── */
  const opraData = {
    'moondrop': [
      ['Moondrop Chu', 'AutoEQ · installed'], ['Moondrop Aria', 'AutoEQ'],
      ['Moondrop A8 · AutoEQ · Measured by crinacle', 'OPRA'],
      ['Moondrop Alice · AutoEQ · Measured by Super Review', 'OPRA']
    ],
    'hd 650': [
      ['Sennheiser HD 650', 'AutoEQ · installed'], ['Sennheiser HD 6XX', 'AutoEQ'],
      ['Sennheiser HD 600', 'AutoEQ'], ['Sennheiser HD 560S', 'AutoEQ']
    ],
    'airpods': [
      ['Apple AirPods Pro 2 · ANC on', 'OPRA'], ['Apple AirPods 4', 'OPRA'],
      ['Apple AirPods Max', 'OPRA'], ['Apple EarPods', 'OPRA']
    ],
    'planar': [
      ['HiFiMAN Edition XS', 'OPRA'], ['Audeze LCD-X', 'OPRA'],
      ['Moondrop Aria', 'AutoEQ'], ['Sennheiser HD 650', 'AutoEQ']
    ]
  };
  const opraQueries = ['moondrop', 'hd 650', 'airpods', 'planar'];
  const opraQueryEl = $('#opra-query'), opraResultsEl = $('#opra-results'), opraCountEl = $('#opra-count');
  function paintOpra(query, animate) {
    if (!opraResultsEl) return;
    opraResultsEl.innerHTML = '';
    (opraData[query] || []).forEach((row, i) => {
      const li = document.createElement('li');
      li.innerHTML = `<b>${row[0]}</b><em>${row[1]}</em>`;
      if (!animate) li.style.opacity = '1', li.style.transform = 'none', li.style.animation = 'none';
      else { li.style.animation = 'none'; void li.offsetWidth; li.style.animation = ''; li.style.animationDelay = (i * 45) + 'ms'; }
      opraResultsEl.appendChild(li);
    });
  }
  function runOpraDemo() {
    if (!opraQueryEl || !opraResultsEl) return;
    opraQueryEl.textContent = opraQueries[0];
    paintOpra(opraQueries[0], !reduced);
    if (reduced) return;
    let qi = 0, ci = opraQueries[0].length, deleting = true;
    const tick = () => {
      if (deleting) {
        ci--;
        opraQueryEl.textContent = opraQueries[qi].slice(0, Math.max(0, ci));
        if (ci <= 0) { qi = (qi + 1) % opraQueries.length; deleting = false; ci = 0; setTimeout(tick, 320); return; }
        setTimeout(tick, 42);
      } else {
        ci++;
        opraQueryEl.textContent = opraQueries[qi].slice(0, ci);
        if (ci >= opraQueries[qi].length) { paintOpra(opraQueries[qi], true); deleting = true; setTimeout(tick, 3000); return; }
        setTimeout(tick, 70 + Math.random() * 50);
      }
    };
    setTimeout(tick, 3200);
  }
  let opraCountDone = false;
  function countUpOpra() {
    if (!opraCountEl || opraCountDone) return; opraCountDone = true;
    if (reduced) { opraCountEl.textContent = '12,594'; return; }
    const start = performance.now(), target = 12594, dur = 1300;
    const step = (now) => {
      const t = clamp((now - start) / dur, 0, 1), e = 1 - Math.pow(1 - t, 3);
      opraCountEl.textContent = Math.round(target * e).toLocaleString('en-US');
      if (t < 1) requestAnimationFrame(step);
    };
    requestAnimationFrame(step);
  }
  const opraCard = $('.card-opra');
  if (opraCard && 'IntersectionObserver' in window) {
    const io = new IntersectionObserver((entries) => {
      if (entries[0]?.isIntersecting) { countUpOpra(); runOpraDemo(); io.disconnect(); }
    }, { threshold: 0.25 });
    io.observe(opraCard);
  } else { if (opraCountEl) opraCountEl.textContent = '12,594'; runOpraDemo(); }

  /* ── Latency + card reveal class ───────────────────────── */
  const latencyCard = $('.card-latency');
  if (latencyCard && 'IntersectionObserver' in window) {
    const io = new IntersectionObserver((entries) => {
      entries.forEach((entry) => { if (entry.isIntersecting) { latencyCard.classList.add('is-visible'); io.unobserve(latencyCard); } });
    }, { threshold: 0.3 });
    io.observe(latencyCard);
  } else latencyCard?.classList.add('is-visible');

  /* ── Theme preview card ────────────────────────────────── */
  const themeData = {
    orng: { bg: '#f8f8f8', fg: '#1a1a1a', line: 'rgba(26,26,26,.18)', accent: '#c43c00' },
    jade: { bg: '#1e2925', fg: '#c1c497', line: 'rgba(193,196,151,.22)', accent: '#92d2ca' },
    matrix: { bg: '#171b17', fg: '#b3ecbf', line: 'rgba(179,236,191,.22)', accent: '#5fe387' },
    vercel: { bg: '#080815', fg: '#f2f2f2', line: 'rgba(242,242,242,.2)', accent: '#8585ff' },
    catppuccin: { bg: '#2a2a3b', fg: '#cdd6f4', line: 'rgba(205,214,244,.2)', accent: '#b6bff7' }
  };
  const themePreview = $('#theme-preview');
  $$('.theme-chips button').forEach((btn) => btn.addEventListener('click', () => {
    const key = btn.dataset.themeChoice, t = themeData[key]; if (!t || !themePreview) return;
    themePreview.dataset.theme = key;
    themePreview.style.setProperty('--tp-bg', t.bg);
    themePreview.style.setProperty('--tp-fg', t.fg);
    themePreview.style.setProperty('--tp-line', t.line);
    themePreview.style.setProperty('--tp-accent', t.accent);
    $$('.theme-chips button').forEach((b) => b.classList.toggle('is-on', b === btn));
  }));

  /* ── ELY gallery: rocker ───────────────────────────────── */
  const rocker = $('#rocker'), rockerLed = $('.rocker-led'), rockerState = $('#rocker-state');
  rocker?.addEventListener('click', () => {
    const on = !rocker.classList.contains('is-on');
    rocker.classList.toggle('is-on', on); rocker.setAttribute('aria-pressed', String(on));
    rockerLed?.classList.toggle('is-off', !on);
    if (rockerState) rockerState.textContent = on ? 'ACTIVE' : 'BYPASSED';
  });

  /* ── ELY gallery: dial ─────────────────────────────────── */
  const dial = $('#dial'), dialHandle = $('#dial-handle'), dialTicks = $('#dial-ticks'), dialValue = $('#dial-value');
  let dialVal = -3;
  function buildDialTicks() {
    if (!dialTicks) return;
    for (let i = 0; i <= 20; i++) {
      const a = (-135 + i * 13.5) * Math.PI / 180;
      const major = i % 5 === 0;
      const r1 = 86, r2 = major ? 96 : 92;
      const line = document.createElementNS(SVG_NS, 'line');
      line.setAttribute('x1', 100 + Math.sin(a) * r1); line.setAttribute('y1', 100 - Math.cos(a) * r1);
      line.setAttribute('x2', 100 + Math.sin(a) * r2); line.setAttribute('y2', 100 - Math.cos(a) * r2);
      line.setAttribute('class', 'dial-tick' + (major ? ' is-major' : ''));
      dialTicks.appendChild(line);
    }
  }
  function paintDial() {
    if (!dial) return;
    const angle = (dialVal / 12) * 135;
    dialHandle?.setAttribute('transform', `rotate(${angle.toFixed(2)} 100 100)`);
    if (dialValue) dialValue.textContent = fmtGain(dialVal);
    dial.setAttribute('aria-valuenow', String(dialVal));
    dial.setAttribute('aria-valuetext', `${fmtGain(dialVal)} decibels`);
  }
  function nudgeDial(v) { dialVal = clamp(Math.round(v * 2) / 2, -12, 12); paintDial(); }
  buildDialTicks(); paintDial();
  let dialDrag = null;
  dial?.addEventListener('pointerdown', (evt) => {
    evt.preventDefault(); dialDrag = { y: evt.clientY, v: dialVal };
    try { dial.setPointerCapture(evt.pointerId); } catch (_) { /* noop */ }
  });
  dial?.addEventListener('pointermove', (evt) => { if (!dialDrag) return; nudgeDial(dialDrag.v + (dialDrag.y - evt.clientY) * 0.16); });
  const endDial = (evt) => { if (!dialDrag) return; dialDrag = null; try { dial.releasePointerCapture(evt.pointerId); } catch (_) { /* noop */ } };
  dial?.addEventListener('pointerup', endDial); dial?.addEventListener('pointercancel', endDial);
  dial?.addEventListener('keydown', (evt) => {
    let d = 0;
    if (evt.key === 'ArrowUp' || evt.key === 'ArrowRight') d = evt.shiftKey ? 2 : 0.5;
    else if (evt.key === 'ArrowDown' || evt.key === 'ArrowLeft') d = evt.shiftKey ? -2 : -0.5;
    else if (evt.key === 'Home') d = -12 - dialVal; else if (evt.key === 'End') d = 12 - dialVal;
    if (!d) return; evt.preventDefault(); nudgeDial(dialVal + d);
  });
  $('#dial-reset')?.addEventListener('click', () => { nudgeDial(-3); });

  /* ── ELY gallery: faders ───────────────────────────────── */
  const faderBank = $('#fader-bank');
  const faderDefaults = [3.5, 1.5, -1.0, -2.5], faderFreqs = ['32', '64', '125', '250'];
  let faderValues = faderDefaults.slice();
  const faderTracks = [];
  function buildFaders() {
    if (!faderBank) return;
    faderValues.forEach((val, i) => {
      const wrap = document.createElement('div'); wrap.className = 'fader';
      const track = document.createElement('div'); track.className = 'fader-track'; track.tabIndex = 0;
      track.setAttribute('role', 'slider'); track.setAttribute('aria-label', `${faderFreqs[i]} hertz band gain`);
      track.setAttribute('aria-valuemin', '-6'); track.setAttribute('aria-valuemax', '6');
      const thumb = document.createElement('div'); thumb.className = 'fader-thumb';
      const label = document.createElement('span'); label.className = 'fader-label'; label.textContent = faderFreqs[i];
      const out = document.createElement('span'); out.className = 'fader-val';
      track.appendChild(thumb); wrap.append(track, label, out); faderBank.appendChild(wrap);
      faderTracks.push({ track, thumb, out, index: i });
    });
  }
  function paintFader(i) {
    const f = faderTracks[i], v = faderValues[i];
    const pct = clamp((6 - v) / 12, 0, 1) * 100;
    f.thumb.style.top = `${pct}%`;
    f.out.textContent = fmtGain(v);
    f.track.setAttribute('aria-valuenow', String(v));
    f.track.setAttribute('aria-valuetext', `${fmtGain(v)} decibels`);
  }
  function setFader(i, v) { faderValues[i] = clamp(Math.round(v * 2) / 2, -6, 6); paintFader(i); }
  buildFaders(); faderTracks.forEach((_, i) => paintFader(i));
  faderTracks.forEach((f, i) => {
    let drag = null;
    f.track.addEventListener('pointerdown', (evt) => {
      evt.preventDefault(); const rect = f.track.getBoundingClientRect();
      drag = { rect };
      try { f.track.setPointerCapture(evt.pointerId); } catch (_) { /* noop */ }
      setFader(i, 6 - clamp((evt.clientY - rect.top) / rect.height, 0, 1) * 12);
    });
    f.track.addEventListener('pointermove', (evt) => { if (!drag) return; const r = f.track.getBoundingClientRect(); setFader(i, 6 - clamp((evt.clientY - r.top) / r.height, 0, 1) * 12); });
    const stop = (evt) => { if (!drag) return; drag = null; try { f.track.releasePointerCapture(evt.pointerId); } catch (_) { /* noop */ } };
    f.track.addEventListener('pointerup', stop); f.track.addEventListener('pointercancel', stop);
    f.track.addEventListener('keydown', (evt) => {
      let d = 0;
      if (evt.key === 'ArrowUp') d = evt.shiftKey ? 1 : 0.5; else if (evt.key === 'ArrowDown') d = evt.shiftKey ? -1 : -0.5;
      else if (evt.key === 'Home') d = 6 - faderValues[i]; else if (evt.key === 'End') d = -6 - faderValues[i]; else if (evt.key === '0') d = -faderValues[i];
      if (!d) return; evt.preventDefault(); setFader(i, faderValues[i] + d);
    });
  });
  $('#faders-reset')?.addEventListener('click', () => { faderValues = faderDefaults.slice(); faderTracks.forEach((_, i) => paintFader(i)); });

  /* ── ELY gallery: level meter ──────────────────────────── */
  const ledMeter = $('#led-meter'), meterDb = $('#meter-db'), meterRms = $('#meter-rms'), meterToggle = $('#meter-toggle');
  const LED_COUNT = 24; const leds = [];
  let meterRunning = true, meterRaf = 0, meterStart = performance.now(), meterVisible = true;
  if (ledMeter) for (let i = 0; i < LED_COUNT; i++) { const led = document.createElement('i'); ledMeter.appendChild(led); leds.push(led); }
  function paintMeter(level) {
    const lit = Math.round(clamp(level, 0.05, 1) * LED_COUNT);
    leds.forEach((led, i) => {
      const on = i < lit;
      led.style.transform = on ? `scaleY(${(0.55 + 0.45 * (i / LED_COUNT)).toFixed(2)})` : 'scaleY(0.28)';
      led.classList.toggle('is-lit', on && i < LED_COUNT - 4);
      led.classList.toggle('is-warm', on && i >= LED_COUNT - 4);
    });
    const db = -24 + clamp(level, 0, 1) * 24;
    if (meterDb) meterDb.textContent = (db < 0 ? '−' : '') + Math.abs(db).toFixed(1);
    if (meterRms) meterRms.textContent = (db - 6 < 0 ? '−' : '') + Math.abs(db - 6).toFixed(1);
  }
  function meterLoop(now) {
    if (!meterRunning || reduced || !meterVisible) { meterRaf = 0; return; }
    const t = (now - meterStart) / 1000;
    const level = 0.58 + 0.2 * Math.sin(t * 2.2) + 0.1 * Math.sin(t * 5.1 + 1.3) + 0.06 * Math.sin(t * 11.4);
    paintMeter(level); meterRaf = requestAnimationFrame(meterLoop);
  }
  function startMeter() { if (!meterRaf && meterRunning && meterVisible && !reduced) meterRaf = requestAnimationFrame(meterLoop); }
  paintMeter(0.67); startMeter();
  meterToggle?.addEventListener('click', () => {
    meterRunning = !meterRunning; meterToggle.setAttribute('aria-pressed', String(meterRunning));
    meterToggle.textContent = meterRunning ? 'Pause meter' : 'Resume meter';
    if (meterRunning) startMeter();
  });
  if (ledMeter && 'IntersectionObserver' in window) {
    new IntersectionObserver((entries) => {
      meterVisible = entries[0]?.isIntersecting ?? true;
      if (meterVisible) startMeter();
      else if (meterRaf) { cancelAnimationFrame(meterRaf); meterRaf = 0; }
    }, { threshold: 0.1 }).observe(ledMeter);
  }

  /* ── ELY gallery: segmented + per-app volume ───────────── */
  $$('.seg button').forEach((btn) => btn.addEventListener('click', () => {
    const group = btn.dataset.seg;
    $$(`.seg button[data-seg="${group}"]`).forEach((b) => b.classList.toggle('is-on', b === btn));
    if (group === 'font') { const sample = $('#seg-sample'); if (sample) sample.dataset.font = btn.dataset.value; }
  }));
  $$('.vol-app').forEach((app) => {
    const range = $('.range', app), out = $('.vol-out', app), mute = $('.mute-btn', app), name = $('.vol-name', app)?.textContent || 'App';
    range?.addEventListener('input', () => { if (out) out.textContent = pad3(range.value); });
    mute?.addEventListener('click', () => {
      const muted = mute.getAttribute('aria-pressed') === 'true';
      mute.setAttribute('aria-pressed', String(!muted));
      mute.setAttribute('aria-label', `${muted ? 'Mute' : 'Unmute'} ${name}`);
      app.classList.toggle('is-muted', !muted);
    });
  });

  /* ── Screenshot gallery ────────────────────────────────── */
  const shots = [
    { src: 'assets/shots/spatial-dark.png', title: '8D spatial audio', desc: 'Spatial audio on the main equalizer page: nine modes including 8D with Circle, Figure 8 and Spiral orbits and Quad with four descending orbiting points, a live orbit plot for 8D and Quad and a small flat visualization for every other mode, live stereo width, Rate, Depth, Room mix and the Output stage.' },
    { src: 'assets/shots/spatial-light.png', title: 'Spatial audio, light', desc: 'The same 8D spatial stage and Output headroom meter in the Orng light palette, with live stereo width and the orbit plot driven by the audio engine.' },
    { src: 'assets/shots/stages-dark.png', title: 'Dynamics, Bass & Output', desc: 'Flat processing stages with live meters: Dynamics gain-reduction history, Bass eight-band low-frequency spectrum, Spatial mode plot and stereo width, and Output segmented headroom.' },
    { src: 'assets/shots/stages-light.png', title: 'Processing stages, light', desc: 'Dynamics, Bass, Spatial audio and Output in the Orng light palette, with live gain reduction, bass energy, spatial visualization and output headroom.' },
    { src: 'assets/shots/new-preset.png', title: 'New preset, full editor', desc: 'Naming a new preset opens the curve, faders, filter knobs and spatial row straight away. Start flat, copy the current preset, or import a file.' },
    { src: 'assets/shots/orng-light.png', title: 'Orng, light', desc: 'The full equalizer in the Orng light palette: paper surfaces, sharp corners, Doto headings, the 10-band curve, faders and knobs.' },
    { src: 'assets/shots/orng-dark.png', title: 'Orng, dark', desc: 'The same editor in ink and amber. Every surface, line and control follows the active palette.' },
    { src: 'assets/shots/osaka-jade.png', title: 'Osaka Jade', desc: 'One of 46 named themes, each with light and dark variants and its own accent. Here the jade palette takes over the whole window.' },
    { src: 'assets/shots/auto-switch.png', title: 'Auto-switch headphones', desc: 'Sennheiser HD 650 takes over the output the moment it connects. Unplug it and Refect returns to the speaker or interface you were using before.' },
    { src: 'assets/shots/ab-dark.png', title: 'Loudness-matched A/B', desc: 'A/B mode splits the preset toggle in the top bar so you can flip between A and B instantly. B is trimmed to match the loudness of A, so you hear tone, not volume.' },
    { src: 'assets/shots/library.png', title: 'OPRA library', desc: 'Search 12,594 measured profiles across 6,230 products, see suggestions for the connected output, install in a click, and keep bundled AutoEQ and Listening packs close at hand.' },
    { src: 'assets/shots/settings-light.png', title: 'Appearance settings', desc: 'Pick a color scheme, accent, font, text size and any of 46 named themes from a searchable gallery with live preview strips.' },
    { src: 'assets/shots/mini.png', title: 'Mini mode', desc: 'The resizable compact window from 420 × 240 with the active preset, bypass, A/B, preamp and level meter. Captured at 2× so the controls stay crisp.', mini: true, width: 840, height: 480 }
  ];
  const shotImage = $('#shot-image'), shotTitle = $('#shot-title'), shotDesc = $('#shot-desc'), shotIndex = $('#shot-index'), shotTotal = $('#shot-total');
  const shotThumbs = $('#shot-thumbs'), shotMain = $('#shot-main'), lightbox = $('#lightbox'), lightboxImage = $('#lightbox-image'), lightboxClose = $('#lightbox-close');
  let shotAt = 0, shotTimer = 0, lastFocus = null;
  function keepThumbVisible(btn) {
    if (!shotThumbs || !btn) return;
    const c = shotThumbs.getBoundingClientRect(), b = btn.getBoundingClientRect();
    if (shotThumbs.scrollWidth > shotThumbs.clientWidth + 2) {
      if (b.left < c.left) shotThumbs.scrollLeft -= (c.left - b.left) + 8;
      else if (b.right > c.right) shotThumbs.scrollLeft += (b.right - c.right) + 8;
    } else if (shotThumbs.scrollHeight > shotThumbs.clientHeight + 2) {
      if (b.top < c.top) shotThumbs.scrollTop -= (c.top - b.top) + 8;
      else if (b.bottom > c.bottom) shotThumbs.scrollTop += (b.bottom - c.bottom) + 8;
    }
  }
  function paintShot(index, animate = true) {
    shotAt = clamp(index, 0, shots.length - 1);
    const shot = shots[shotAt];
    const apply = () => {
      shotMain?.classList.toggle('is-mini', Boolean(shot.mini));
      if (shotImage) {
        shotImage.src = shot.src;
        shotImage.alt = shot.mini ? 'Refect mini mode: Late Night preset with bypass, A/B, preamp and level meter' : `Refect — ${shot.title}`;
        shotImage.width = shot.width || 1360;
        shotImage.height = shot.height || 820;
      }
      if (shotTitle) shotTitle.textContent = shot.title;
      if (shotDesc) shotDesc.textContent = shot.desc;
      if (shotIndex) shotIndex.textContent = String(shotAt + 1).padStart(2, '0');
      if (shotTotal) shotTotal.textContent = String(shots.length).padStart(2, '0');
      $$('.shot-thumb').forEach((b, i) => {
        const on = i === shotAt;
        b.classList.toggle('is-on', on); b.setAttribute('aria-selected', String(on));
        if (on && animate) keepThumbVisible(b);
      });
    };
    if (!animate || reduced || !shotMain) { apply(); return; }
    shotMain.classList.add('is-changing');
    clearTimeout(shotTimer);
    shotTimer = setTimeout(() => { apply(); shotMain.classList.remove('is-changing'); }, 150);
  }
  shots.forEach((shot, i) => {
    const b = document.createElement('button');
    b.type = 'button'; b.className = 'shot-thumb'; b.setAttribute('role', 'tab'); b.setAttribute('aria-selected', String(i === 0));
    if (shot.mini) b.dataset.shot = 'mini';
    b.innerHTML = `<img src="${shot.src}" alt="" width="76" height="46" loading="lazy"><span>${shot.title}</span>`;
    b.addEventListener('click', () => paintShot(i));
    shotThumbs?.appendChild(b);
  });
  paintShot(0, false);
  shotMain?.addEventListener('click', () => {
    if (!lightbox || !lightboxImage) return;
    lastFocus = document.activeElement;
    lightboxImage.src = shots[shotAt].src; lightboxImage.alt = `Refect — ${shots[shotAt].title}`;
    lightbox.hidden = false; lightboxClose?.focus();
  });
  function closeLightbox() { if (!lightbox || lightbox.hidden) return; lightbox.hidden = true; lastFocus?.focus?.(); }
  lightboxClose?.addEventListener('click', closeLightbox);
  lightbox?.addEventListener('click', (e) => { if (e.target === lightbox) closeLightbox(); });
  document.addEventListener('keydown', (e) => {
    if (!lightbox || lightbox.hidden) return;
    if (e.key === 'Escape') closeLightbox();
    else if (e.key === 'ArrowRight') { paintShot(shotAt + 1); if (lightboxImage) lightboxImage.src = shots[shotAt].src; }
    else if (e.key === 'ArrowLeft') { paintShot(shotAt - 1); if (lightboxImage) lightboxImage.src = shots[shotAt].src; }
  });

  /* ── Install tabs + copy ───────────────────────────────── */
  const installs = {
    linux: {
      code: [
        '<span class="tok-c"># Linux x86_64 / arm64 — installs the latest release</span>',
        '<span class="tok-cmd">curl</span> -fsSL https://wixisse.github.io/refect/install.sh | <span class="tok-k">sh</span>',
        '',
        '<span class="tok-c"># optional: pin a release</span>',
        '<span class="tok-cmd">curl</span> -fsSL https://wixisse.github.io/refect/install.sh | <span class="tok-k">sh -s -- --version 0.4.10</span>'
      ].join('\n'),
      raw: 'curl -fsSL https://wixisse.github.io/refect/install.sh | sh',
      note: '<span>Linux x86_64 / arm64 · tar.gz + AppImage</span><span>SHA-256 verified · no sudo</span>'
    },
    macos: {
      code: [
        '<span class="tok-c"># macOS 14.2+ — Apple Silicon or Intel</span>',
        '<span class="tok-cmd">curl</span> -fsSL https://wixisse.github.io/refect/install.sh | <span class="tok-k">sh</span>',
        '',
        '<span class="tok-c"># optional: pin a release</span>',
        '<span class="tok-cmd">curl</span> -fsSL https://wixisse.github.io/refect/install.sh | <span class="tok-k">sh -s -- --version 0.4.10</span>'
      ].join('\n'),
      raw: 'curl -fsSL https://wixisse.github.io/refect/install.sh | sh',
      note: '<span>macOS 14.2+ · Intel / Apple Silicon · tar.gz + DMG</span><span>SHA-256 verified · no sudo</span>'
    },
    windows: {
      code: [
        '<span class="tok-c"># Windows 10 / 11 · x64 or ARM64 — PowerShell 5.1 or newer</span>',
        '<span class="tok-cmd">irm</span> https://raw.githubusercontent.com/wixisse/refect/main/install.ps1 | <span class="tok-k">iex</span>',
        '',
        '<span class="tok-c"># optional: pin a release</span>',
        '<span class="tok-k">$env:REFECT_VERSION</span> = \'0.4.10\'',
        '<span class="tok-cmd">irm</span> https://raw.githubusercontent.com/wixisse/refect/main/install.ps1 | <span class="tok-k">iex</span>'
      ].join('\n'),
      raw: 'irm https://raw.githubusercontent.com/wixisse/refect/main/install.ps1 | iex',
      note: '<span>Windows 10 / 11 · x64 + ARM64</span><span>SHA-256 verified · no admin</span>'
    }
  };
  const terminalCode = $('#terminal-body code'), terminalNote = $('#terminal-foot');
  let activeOs = 'linux';
  function setInstall(os) {
    const data = installs[os]; if (!data) return; activeOs = os;
    if (terminalCode) terminalCode.innerHTML = data.code;
    if (terminalNote) terminalNote.innerHTML = data.note;
    $$('.terminal-tabs button').forEach((b) => { const on = b.dataset.os === os; b.setAttribute('aria-selected', String(on)); });
  }
  $$('.terminal-tabs button').forEach((b) => b.addEventListener('click', () => setInstall(b.dataset.os)));
  setInstall('linux');
  $('#copy-command')?.addEventListener('click', async () => {
    const text = installs[activeOs]?.raw || '';
    try {
      await navigator.clipboard.writeText(text);
      const label = $('#copy-label'); if (label) label.textContent = 'Copied';
      toast('Install commands copied');
      setTimeout(() => { if (label) label.textContent = 'Copy'; }, 1800);
    } catch (_) {
      const ta = document.createElement('textarea'); ta.value = text; ta.style.position = 'fixed'; ta.style.opacity = '0'; document.body.appendChild(ta); ta.select();
      try { document.execCommand('copy'); toast('Install commands copied'); } catch (__) { toast('Copy unavailable — select the commands manually'); }
      ta.remove();
    }
  });

  /* ── Keep dot field & colour state fresh ───────────────── */
  window.addEventListener('pageshow', () => {
    const stored = readStoredTheme();
    if (stored && stored !== root.dataset.theme) setTheme(stored, false);
    resizeDots(); if (reduced) drawDots(0);
  });
  window.addEventListener('storage', (event) => {
    if (event.key !== 'refect-theme') return;
    setTheme(event.newValue === 'ink' ? 'ink' : 'paper', false);
  });
})();
