"use client";

import { useEffect, useState } from "react";

const PAGES = [
  ["dictee", "Dictée"],
  ["partout", "Partout"],
  ["app", "L'app"],
  ["sessions", "Sessions"],
  ["prive", "Chez toi"],
  ["modeles", "Modèles"],
  ["telecharger", "Télécharger"],
] as const;

/** Le sommaire est dans la marge ; un trait d'encre marque où tu en es. */
export function Sommaire() {
  const [here, setHere] = useState<string>("dictee");

  useEffect(() => {
    const seen = new IntersectionObserver(
      (entries) => {
        for (const e of entries) {
          if (e.isIntersecting) {
            setHere(e.target.id);
          }
        }
      },
      { rootMargin: "-35% 0px -60% 0px" },
    );
    for (const [id] of PAGES) {
      const section = document.getElementById(id);
      if (section !== null) {
        seen.observe(section);
      }
    }
    return () => {
      seen.disconnect();
    };
  }, []);

  return (
    <nav aria-label="Sommaire">
      <ul className="sommaire">
        {PAGES.map(([id, name]) => (
          <li key={id}>
            <a href={`#${id}`} aria-current={here === id ? "location" : undefined}>
              {name}
            </a>
          </li>
        ))}
      </ul>
    </nav>
  );
}
