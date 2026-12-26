"use client";

import { useState } from "react";

const SHOTS = [
  { id: "dictee", name: "Dictée", say: "Tes mots se posent sur la ligne pendant que tu parles. Les boucles, c'est ta voix qui n'est pas encore lue." },
  { id: "historique", name: "Historique", say: "Tout ce que tu as dicté, rangé par jour. Un clic le recopie." },
  { id: "raccourcis", name: "Raccourcis", say: "Chaque raccourci se change : appuie sur les touches que tu veux." },
  { id: "apparence", name: "Apparence", say: "Cinq encres, le cahier le jour, l'ardoise la nuit, et la bande où tu veux sur l'écran." },
] as const;

export function Gallery() {
  const [shot, setShot] = useState(0);
  const [night, setNight] = useState(false);
  const { id, name, say } = SHOTS[shot];
  const file = `/captures/${id}-${night ? "nuit" : "jour"}`;

  return (
    <div className="gallery">
      <div className="gallery__bar">
        <div className="tabs" role="group" aria-label="Écran montré">
          {SHOTS.map((s, i) => (
            <button key={s.id} type="button" aria-pressed={i === shot} onClick={() => setShot(i)}>
              {s.name}
            </button>
          ))}
        </div>
        <div className="tabs" role="group" aria-label="Thème">
          <button type="button" aria-pressed={!night} onClick={() => setNight(false)}>
            Cahier
          </button>
          <button type="button" aria-pressed={night} onClick={() => setNight(true)}>
            Ardoise
          </button>
        </div>
      </div>
      <picture>
        <source media="(max-width: 640px)" srcSet={`${file}-petit.webp`} width={1360} height={1040} />
        <img src={`${file}.webp`} width={2080} height={1440} alt={`L'écran ${name} de Flash STT`} />
      </picture>
      <p className="gallery__say" aria-live="polite">
        {say}
      </p>
    </div>
  );
}
