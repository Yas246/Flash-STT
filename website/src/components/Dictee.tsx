"use client";

import { useEffect, useState } from "react";
import { Loops } from "./Loops";

const PHRASES = [
  "Salut Aïcha, je te confirme la livraison de vendredi.",
  "La réunion de demain est décalée à quinze heures.",
  "Rappelle-moi d'acheter du pain, des œufs et deux kilos de riz.",
];

/** Une syllabe toutes les 130 ms ; les mots suivent la voix de cinq syllabes. */
const BEAT = 130;
const LATE = 5;
const HOLD = 22;

type Syllable = { word: number; level: number };

/** Les hauteurs sont tirées des lettres : la même phrase donne le même tracé. */
function syllables(words: readonly string[]): Syllable[] {
  return words.flatMap((w, word) => {
    const count = Math.max(1, Math.round(w.length / 3));
    const loops = Array.from({ length: count }, (_, i) => {
      const seed = w.charCodeAt(i % w.length) * 31 + word * 17 + i * 53;
      return { word, level: 0.15 + ((seed % 83) / 83) * 0.8 };
    });
    return w.endsWith(",") ? [...loops, { word, level: 0 }] : loops;
  });
}

const SCRIPT = PHRASES.map((phrase) => {
  const words = phrase.split(" ");
  return { phrase, words, spoken: syllables(words) };
});

/** La page s'écrit comme dans l'app : des boucles, puis les mots. */
export function Dictee() {
  // La première phrase est déjà écrite : la page se lit sans attendre.
  const [{ page, beat }, turn] = useState({ page: 0, beat: SCRIPT[0].spoken.length + LATE + HOLD / 2 });

  useEffect(() => {
    if (window.matchMedia("(prefers-reduced-motion: reduce)").matches) {
      return undefined;
    }
    const timer = window.setInterval(() => {
      if (document.hidden) {
        return;
      }
      turn((now) => {
        const over = now.beat >= SCRIPT[now.page].spoken.length + LATE + HOLD;
        return over ? { page: (now.page + 1) % SCRIPT.length, beat: 0 } : { ...now, beat: now.beat + 1 };
      });
    }, BEAT);
    return () => {
      window.clearInterval(timer);
    };
  }, []);

  const { phrase, words, spoken } = SCRIPT[page];
  const heard = Math.max(0, beat - LATE);
  const written = heard < spoken.length ? spoken[heard].word : words.length;
  const waiting = spoken.slice(heard, beat).map((s) => s.level);

  return (
    <p className="dictee" role="img" aria-label={`Exemple de dictée : ${phrase}`}>
      {words.slice(0, written).map((w, i) => (
        <span key={`${page}-${i}`}>{w} </span>
      ))}
      <Loops levels={waiting} />
      <span className="caret" />
    </p>
  );
}
