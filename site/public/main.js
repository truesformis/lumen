const nav = document.getElementById("nav");
if (nav) {
  const onScroll = () => nav.classList.toggle("scrolled", window.scrollY > 8);
  onScroll();
  window.addEventListener("scroll", onScroll, { passive: true });
}

const items = document.querySelectorAll("[data-reveal]");
const reduceMotion = window.matchMedia("(prefers-reduced-motion: reduce)").matches;

if ("IntersectionObserver" in window && !reduceMotion) {
  const observer = new IntersectionObserver(
    (entries) => {
      for (const entry of entries) {
        if (entry.isIntersecting) {
          entry.target.classList.add("in");
          observer.unobserve(entry.target);
        }
      }
    },
    { rootMargin: "0px 0px -8% 0px", threshold: 0.08 },
  );
  items.forEach((item) => observer.observe(item));
} else {
  items.forEach((item) => item.classList.add("in"));
}

// Hero demo: type a query, show its results, then move to the next example.
const queryEl = document.getElementById("demo-query");
const scenes = Array.from(document.querySelectorAll(".scene"));
const demos = [
  { text: "budget", hold: 3200 },
  { text: "125 * 34", hold: 2600 },
  { text: "10 km to miles", hold: 3000 },
  { text: "pdf modified yesterday", hold: 3400 },
];

if (queryEl && scenes.length === demos.length && !reduceMotion) {
  const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));
  const showScene = (index) => {
    scenes.forEach((scene, i) => scene.classList.toggle("is-active", i === index));
  };
  const hideScenes = () => scenes.forEach((scene) => scene.classList.remove("is-active"));

  const typeText = async (text) => {
    for (let i = 1; i <= text.length; i += 1) {
      queryEl.textContent = text.slice(0, i);
      await sleep(52 + Math.random() * 46);
    }
  };

  const eraseText = async (text) => {
    for (let i = text.length; i >= 0; i -= 1) {
      queryEl.textContent = text.slice(0, i);
      await sleep(22);
    }
  };

  const runDemo = async () => {
    let index = 0;
    // First scene and "budget" are already in the markup.
    await sleep(600);
    while (true) {
      await sleep(demos[index].hold);
      hideScenes();
      await eraseText(demos[index].text);
      index = (index + 1) % demos.length;
      await typeText(demos[index].text);
      showScene(index);
    }
  };

  setTimeout(() => {
    void runDemo();
  }, 900);
}
