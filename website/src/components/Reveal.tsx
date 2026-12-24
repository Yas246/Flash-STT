"use client";

import { useEffect } from "react";

// Apparition discrète des sections au défilement (fondu + légère montée).
// Sans JavaScript ou avec « réduire les animations », tout reste visible.
export function Reveal() {
  useEffect(() => {
    if (window.matchMedia("(prefers-reduced-motion: reduce)").matches) return;
    const items = Array.from(document.querySelectorAll<HTMLElement>("[data-reveal]"));
    const io = new IntersectionObserver(
      (entries) => {
        for (const e of entries) {
          if (e.isIntersecting) {
            e.target.classList.add("is-in");
            io.unobserve(e.target);
          }
        }
      },
      { rootMargin: "0px 0px -8% 0px", threshold: 0.08 },
    );
    for (const el of items) {
      if (el.getBoundingClientRect().top > window.innerHeight * 0.92) {
        el.classList.add("is-pending");
        io.observe(el);
      }
    }
    return () => io.disconnect();
  }, []);
  return null;
}
