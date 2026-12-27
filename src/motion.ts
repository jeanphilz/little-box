// Movement shared by all the windows. A spring keeps its speed when its target
// changes on the way: what moves never stops nor jumps. The curves of the
// stylesheets are in design-system.css.

/** Animations are wanted, both by the settings and by the system. */
export function moving() {
  return (
    document.documentElement.dataset.motion !== "off" &&
    !window.matchMedia("(prefers-reduced-motion: reduce)").matches
  );
}

/** One of the curves of design-system.css, for `Element.animate`. */
export function curve(name: "--spring" | "--spring-bouncy" = "--spring") {
  return getComputedStyle(document.documentElement).getPropertyValue(name).trim() || "ease-out";
}

/** Position and speed after `seconds`. */
export function step(value: number, speed: number, target: number, seconds: number) {
  const parts = 4;
  const dt = seconds / parts;
  for (let part = 0; part < parts; part++) {
    speed += (230 * (target - value) - 23 * speed) * dt;
    value += speed * dt;
  }
  return [value, speed] as const;
}

/** A number that goes to its target like a spring. `rest`: it has arrived. */
export function spring(apply: (value: number) => void, rest = () => {}) {
  let value = 0;
  let speed = 0;
  let target = 0;
  let frame = 0;
  let last = 0;

  function set(next: number) {
    cancelAnimationFrame(frame);
    frame = 0;
    value = target = next;
    speed = 0;
    apply(value);
    rest();
  }

  function tick(now: number) {
    // A page that was busy goes on from where it was.
    const seconds = Math.min(0.032, Math.max(0.001, (now - last) / 1000));
    last = now;
    [value, speed] = step(value, speed, target, seconds);
    if (Math.abs(target - value) < 0.2 && Math.abs(speed) < 4) return set(target);
    apply(value);
    frame = requestAnimationFrame(tick);
  }

  return {
    get target() {
      return target;
    },
    set,
    to(next: number) {
      if (!moving() || document.hidden) return set(next);
      target = next;
      if (frame) return;
      last = performance.now();
      frame = requestAnimationFrame(tick);
    },
  };
}

const top = (node: Element) => node.getBoundingClientRect().top;

/** Where these lines are now, even in the middle of a move. The function
 * returned makes those that are still there slide from that place. */
export function slide(lines: Iterable<readonly [unknown, HTMLElement]>) {
  if (!moving()) return () => {};
  const before = new Map(Array.from(lines, ([key, node]) => [key, top(node)]));
  return (after: Iterable<readonly [unknown, HTMLElement]>, appear = true) => {
    const nodes = Array.from(after);
    for (const [, node] of nodes) {
      for (const animation of node.getAnimations()) if (animation.id === "slide") animation.cancel();
    }
    // Read together, then animated: one layout only.
    const places = nodes.map(([, node]) => top(node));
    const easing = curve();
    nodes.forEach(([key, node], index) => {
      const from = before.get(key);
      if (from === undefined) {
        if (appear) node.animate([{ opacity: 0, transform: "translateY(8px) scale(0.98)" }, {}], { duration: 220, easing, id: "slide" });
        return;
      }
      const by = from - places[index];
      if (Math.abs(by) < 1) return;
      node.animate([{ transform: `translateY(${by}px)` }, { transform: "none" }], { duration: 380, easing, id: "slide" });
    });
  };
}

/** Fades what has left the page, then forgets it. */
export function fade(node: HTMLElement, to: Keyframe = {}) {
  node.setAttribute("aria-hidden", "true");
  node.inert = true;
  const animation = node.animate([{ opacity: 1 }, { opacity: 0, ...to }], { duration: 140, easing: "ease-out", fill: "forwards" });
  animation.onfinish = () => node.remove();
  animation.oncancel = () => node.remove();
}
