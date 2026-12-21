"use strict";

// Navigation is expanded without JS, including on narrow displays.
const menu = document.querySelector(".menu");
const bar = document.querySelector(".bar");
const compact = matchMedia("(max-width: 960px)");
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
      group = links.filter(el => !el.closest("[hidden]"));
      index = group.indexOf(link);
      for (const button of dialog.querySelectorAll("#prev, #next")) button.hidden = group.length <= 1;
      show(0);
      dialog.showModal();
    });
  }
  dialog.querySelector("#close").addEventListener("click", () => dialog.close());
  dialog.querySelector("#prev").addEventListener("click", () => show(-1));
  dialog.querySelector("#next").addEventListener("click", () => show(1));
  dialog.addEventListener("click", event => { if (event.target === dialog) dialog.close(); });
  dialog.addEventListener("keydown", event => {
    if (event.key === "ArrowLeft") show(-1);
    if (event.key === "ArrowRight") show(1);
  });
}
const dialog = document.querySelector("dialog");
if (dialog.showModal) screenshots(dialog);

function contents(aside) {
  const tree = aside.querySelector("details");
  const links = [...aside.querySelectorAll(".topics a")];
  const sections = links.map(link => document.querySelector(link.hash));
  const phone = matchMedia("(max-width: 760px)");
  const adapt = () => { tree.open = !phone.matches; };
  adapt();
  phone.addEventListener("change", adapt);
  const search = aside.querySelector("input");
  search.parentElement.hidden = false;
  search.addEventListener("input", () => {
    const key = search.value.trim().toLowerCase();
    for (const link of links) link.parentElement.hidden = !link.textContent.toLowerCase().includes(key);
    aside.querySelector(".empty").hidden = links.some(link => !link.parentElement.hidden);
  });
  search.addEventListener("keydown", event => {
    if (event.key === "Enter") links.find(link => !link.parentElement.hidden)?.click();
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
    if (position.top < visible.top || position.bottom > visible.bottom) {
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
    label("Copy code");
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
      setTimeout(() => { copy.replaceChildren(icon); label("Copy code"); }, 1800);
    });
  }
}
