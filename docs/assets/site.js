"use strict";

// Navigation is expanded without JS, including on narrow displays.
const menu = document.querySelector(".menu");
const bar = document.querySelector(".bar");
const compact = matchMedia("(max-width: 1090px)");
function closeMenu() {
  menu.setAttribute("aria-expanded", "false");
  menu.hidden = !compact.matches;
}
compact.addEventListener("change", closeMenu);
closeMenu();
menu.addEventListener("click", () => {
  menu.setAttribute("aria-expanded", String(menu.getAttribute("aria-expanded") !== "true"));
});
document.addEventListener("keydown", event => {
  if (event.key === "Escape" && menu.getAttribute("aria-expanded") === "true") {
    closeMenu();
    menu.focus();
  }
});
document.addEventListener("click", event => {
  if (!bar.contains(event.target)) closeMenu();
});

// Only the selected category may run a timer. Keep its own position when
// switching tabs and use groups of two native-size player windows when possible.
const noMotion = matchMedia("(prefers-reduced-motion: reduce)");
const hoverPointer = matchMedia("(hover: hover)");
const dialog = document.querySelector("dialog");
const decks = new Map();
let rotations = !noMotion.matches;

function buildDeck(gallery) {
  const panel = gallery.closest(".slide");
  const tray = gallery.querySelector(".visual");
  const description = panel.querySelector(".description");
  const notes = [...description.querySelectorAll("[data-view]")];
  const frames = [...tray.querySelectorAll("figure")];
  const rail = gallery.querySelector(".rail");
  const label = rail.querySelector(".frame-title");
  const dots = rail.querySelector(".dots");
  const rotate = rail.querySelector(".rotate");
  const titleOf = page => page.map(frame => frame.querySelector("figcaption").textContent).join(" + ");
  const keyOf = page => page.map(frame => frame.dataset.screen).join("+");
  const captions = new Set(notes.map(note => note.dataset.view));
  const pairWidth = Number(gallery.dataset.pairWidth);
  let pages = frames.map(frame => [frame]);
  let current = 0;
  let paired = false;
  let timer;
  let visible = false;
  let hold = false;
  let playHere = false;

  function render() {
    const shown = pages[current];
    for (const frame of frames) frame.hidden = !shown.includes(frame);
    label.textContent = titleOf(shown);
    const key = keyOf(shown);
    for (const note of notes) note.hidden = note.dataset.view !== key;
    for (const [i, dot] of [...dots.children].entries()) {
      dot.setAttribute("aria-current", String(i === current));
    }
    // Avoid a blank flash when a previously hidden tab rotates for the first time.
    if (!panel.hidden) {
      const next = pages[(current + 1) % pages.length];
      for (const frame of next) frame.querySelector("img").loading = "eager";
    }
  }

  function schedule() {
    clearTimeout(timer);
    const enabled = rotations && !hold;
    const title = enabled ? "Pause slideshow" : "Play slideshow";
    rotate.title = title;
    rotate.setAttribute("aria-label", title);
    rotate.dataset.playing = String(enabled);
    const interacting = panel.contains(document.activeElement)
      || (hoverPointer.matches && panel.matches(":hover"));
    if (pages.length <= 1 || !enabled || !visible || document.hidden || panel.hidden
        || dialog.open || (interacting && !playHere)) {
      description.setAttribute("aria-live", "polite");
      return;
    }
    description.setAttribute("aria-live", "off");
    timer = setTimeout(() => {
      current = (current + 1) % pages.length;
      render();
      schedule();
    }, 6000);
  }

  function select(index) {
    hold = true;
    playHere = false;
    current = (index + pages.length) % pages.length;
    render();
    schedule();
  }

  function layout() {
    if (panel.hidden) return;
    const wide = pairWidth > 0 && tray.clientWidth >= pairWidth;
    if (paired !== wide || !dots.children.length) {
      // Only a joint caption allows a pair. Keep the same picture in view
      // across resizes, even when single and paired pages alternate.
      const active = pages[current].find(frame => frame.contains(document.activeElement)) ?? pages[current][0];
      paired = wide;
      pages = [];
      for (const frame of frames) {
        const last = pages.at(-1);
        if (wide && last?.length === 1 && captions.has(keyOf([last[0], frame]))) last.push(frame);
        else pages.push([frame]);
      }
      current = pages.findIndex(page => page.includes(active));
      dots.replaceChildren();
      for (const [i, page] of pages.entries()) {
        const button = document.createElement("button");
        button.title = titleOf(page);
        button.setAttribute("aria-label", "Show " + button.title);
        button.addEventListener("click", () => select(i));
        dots.append(button);
      }
    }
    rail.hidden = pages.length <= 1;
    render();
    schedule();
  }

  gallery.dataset.ready = "";
  gallery.setAttribute("aria-roledescription", "carousel");
  rail.querySelector(".back").addEventListener("click", () => select(current - 1));
  rail.querySelector(".forward").addEventListener("click", () => select(current + 1));
  rotate.addEventListener("click", () => {
    rotations = !(rotations && !hold);
    hold = false;
    playHere = rotations;
    for (const deck of decks.values()) deck.schedule();
  });
  gallery.addEventListener("keydown", event => {
    if (!["ArrowRight", "ArrowLeft", "Home", "End"].includes(event.key)) return;
    event.preventDefault();
    const focused = document.activeElement;
    const next = {ArrowRight: current + 1, ArrowLeft: current - 1, Home: 0, End: pages.length - 1};
    select(next[event.key]);
    if (tray.contains(focused)) pages[current][0].querySelector("a").focus({ preventScroll: true });
    if (dots.contains(focused)) dots.children[current].focus({ preventScroll: true });
  });
  for (const event of ["pointerenter", "pointerleave", "focusin", "focusout"]) {
    panel.addEventListener(event, () => {
      playHere = false;
      queueMicrotask(schedule);
    });
  }
  new IntersectionObserver(([entry]) => {
    visible = entry.isIntersecting && entry.intersectionRatio >= .4;
    schedule();
  }, { threshold: [0, .4] }).observe(tray);
  new ResizeObserver(layout).observe(tray);
  document.addEventListener("visibilitychange", schedule);
  dialog.addEventListener("close", schedule);
  return { layout, schedule, reveal(link) {
    const index = pages.findIndex(page => page.some(frame => frame.contains(link)));
    if (index < 0) return;
    if (index !== current) select(index);
    link.focus({ preventScroll: true });
    schedule();
  } };
}

for (const gallery of document.querySelectorAll(".gallery")) {
  decks.set(gallery, buildDeck(gallery));
}
noMotion.addEventListener("change", () => {
  rotations = !noMotion.matches;
  for (const deck of decks.values()) deck.schedule();
});

// All slides are ordinary linked sections until the tab controls are ready.
function tour(nav) {
  const tabs = [...nav.querySelectorAll("a")];
  const panels = tabs.map(tab => document.querySelector(tab.hash));
  nav.setAttribute("role", "tablist");
  function choose(selected, focus) {
    tabs.forEach((tab, index) => {
      const active = index === selected;
      panels[index].hidden = !active;
      tab.tabIndex = active ? 0 : -1;
      tab.setAttribute("aria-selected", String(active));
    });
    for (const [gallery, deck] of decks) {
      if (gallery.closest(".slide").hidden) deck.schedule();
      else deck.layout();
    }
    if (focus) tabs[selected].focus({ preventScroll: true });
  }
  tabs.forEach((tab, index) => {
    tab.setAttribute("role", "tab");
    tab.setAttribute("aria-controls", panels[index].id);
    panels[index].setAttribute("role", "tabpanel");
    panels[index].setAttribute("aria-labelledby", tab.id);
    tab.addEventListener("click", event => {
      event.preventDefault();
      choose(index, true);
    });
    tab.addEventListener("keydown", event => {
      const actions = { ArrowLeft: index - 1, ArrowRight: index + 1, Home: 0, End: tabs.length - 1, " ": index };
      if (!Object.hasOwn(actions, event.key)) return;
      event.preventDefault();
      choose((actions[event.key] + tabs.length) % tabs.length, true);
    });
  });
  const fromHash = () => {
    const index = tabs.findIndex(tab => tab.hash === location.hash);
    if (index !== -1) choose(index, false);
  };
  choose(0, false);
  fromHash();
  window.addEventListener("hashchange", fromHash);
}
const choices = document.querySelector(".choices");
if (choices) tour(choices);

// A native dialog handles focus, modal navigation and Escape. Clicking the
// large view opens the unscaled PNG, useful on smaller displays.
function screenshots(dialog) {
  const links = [...document.querySelectorAll(".photo, .inspect")];
  const full = dialog.querySelector("#full");
  const image = new Image();
  full.append(image);
  const caption = dialog.querySelector("#caption");
  let index = 0;
  let group = [];
  function show(offset) {
    index = (index + group.length + offset) % group.length;
    const link = group[index];
    full.href = link.href;
    image.src = link.href;
    image.alt = link.querySelector("img")?.alt || link.textContent.trim();
    caption.textContent = image.alt;
  }
  caption.setAttribute("aria-live", "polite");
  for (const link of links) {
    link.setAttribute("aria-haspopup", "dialog");
    link.addEventListener("click", event => {
      if (event.metaKey || event.ctrlKey || event.shiftKey || event.altKey) return;
      event.preventDefault();
      const gallery = link.closest(".gallery");
      group = gallery ? [...gallery.querySelectorAll(".photo")] : links;
      index = group.indexOf(link);
      for (const button of dialog.querySelectorAll("#prev, #next")) button.hidden = group.length <= 1;
      show(0);
      dialog.showModal();
      decks.get(gallery)?.schedule();
    });
  }
  dialog.addEventListener("close", () => {
    const link = group[index];
    decks.get(link.closest(".gallery"))?.reveal(link);
  });
  dialog.querySelector("#close").addEventListener("click", () => dialog.close());
  dialog.querySelector("#prev").addEventListener("click", () => show(-1));
  dialog.querySelector("#next").addEventListener("click", () => show(1));
  dialog.addEventListener("click", event => { if (event.target === dialog) dialog.close(); });
  dialog.addEventListener("keydown", event => {
    if (event.key === "ArrowLeft") show(-1);
    if (event.key === "ArrowRight") show(1);
  });
}
if (dialog.showModal) screenshots(dialog);

function contents(aside) {
  const tree = aside.querySelector("details");
  const links = [...aside.querySelectorAll(".topics a")];
  const sections = links.map(link => document.getElementById(decodeURIComponent(link.hash.slice(1))));
  const normalize = value => value.toLowerCase().replace(/\s+/g, " ").trim();
  // Index each paragraph and table under its own heading, once. A search for
  // an option such as --sgb-bootrom can then go directly to its reference.
  const entries = sections.map((heading, index) => {
    const body = [];
    for (let p = heading.nextElementSibling; p && !p.matches("h2, h3, .source"); p = p.nextElementSibling) {
      body.push(p.textContent);
    }
    return { link: links[index], title: normalize(links[index].textContent), text: normalize(body.join(" ")) };
  });
  const phone = matchMedia("(max-width: 760px)");
  const adapt = () => { tree.open = !phone.matches; };
  adapt();
  phone.addEventListener("change", adapt);
  const search = aside.querySelector("input");
  search.parentElement.hidden = false;
  const topics = aside.querySelector(".topics");
  let first = null;
  search.addEventListener("input", () => {
    const key = normalize(search.value);
    const words = key.split(" ");
    // Prefer exact headings to passing mentions. Keep document order for
    // ties and restore the complete outline when the search is cleared.
    const matches = entries.filter(({ title, text }) =>
      words.every(word => title.includes(word) || text.includes(word)));
    if (key) {
      const rank = ({ title }) => title === key ? 0 : title.includes(key) ? 1 : 2;
      matches.sort((a, b) => rank(a) - rank(b));
    }
    topics.replaceChildren(...matches.map(({ link }) => link.parentElement));
    topics.classList.toggle("filtered", Boolean(key));
    first = matches[0]?.link;
    aside.querySelector(".empty").hidden = Boolean(first);
    topics.scrollTop = 0;
    if (!phone.matches) aside.scrollTop = 0;
  });
  search.addEventListener("keydown", event => {
    if (event.key === "Enter" && !event.isComposing) first?.click();
  });
  for (const link of links) {
    link.addEventListener("click", () => {
      if (phone.matches) tree.open = false;
    });
  }
  let current = -1;
  function point() {
    let found = -1;
    for (const [i, heading] of sections.entries()) {
      if (heading.getBoundingClientRect().top <= 80) found = i;
    }
    if (found === current) return;
    links[current]?.removeAttribute("aria-current");
    current = found;
    links[current]?.setAttribute("aria-current", "location");
    if (current < 0 || phone.matches || !tree.open || search.value || aside.contains(document.activeElement)) return;
    const visible = aside.getBoundingClientRect();
    const position = links[current].getBoundingClientRect();
    const top = Math.max(visible.top, search.parentElement.getBoundingClientRect().bottom);
    if (position.top < top || position.bottom > visible.bottom) {
      aside.scrollTop += position.top - visible.top - visible.height / 2;
    }
  }
  window.addEventListener("scroll", point, { passive: true });
  window.addEventListener("resize", point);
  point();
}
const aside = document.querySelector("aside");
if (aside) contents(aside);

// Copy the command exactly, without the button label or trailing newline.
if (navigator.clipboard?.writeText) {
  for (const block of document.querySelectorAll("pre")) {
    const wrapper = document.createElement("div");
    wrapper.className = "code";
    const copy = document.createElement("button");
    const label = text => { copy.title = text; copy.setAttribute("aria-label", text); };
    const action = block.dataset.copy || "Copy code";
    label(action);
    copy.innerHTML = '<svg width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" aria-hidden="true"><path d="M8 8h12v13H8zM4 16V3h12"/></svg>';
    block.before(wrapper);
    wrapper.append(block, copy);
    const icon = copy.firstChild;
    copy.addEventListener("click", async () => {
      try {
        await navigator.clipboard.writeText(block.textContent.trimEnd());
        copy.textContent = "✓";
        label("Copied");
      } catch {
        const range = document.createRange();
        range.selectNodeContents(block);
        const selection = getSelection();
        selection.removeAllRanges();
        selection.addRange(range);
        label("Selected. Use your copy shortcut.");
        copy.textContent = "!";
      }
      setTimeout(() => { copy.replaceChildren(icon); label(action); }, 1800);
    });
  }
}
