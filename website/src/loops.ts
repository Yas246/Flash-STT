// Les boucles d'écriture, tracées comme dans l'app (app/src/ui/stage.rs) :
// une syllabe forte fait un grand « l », une faible un petit « e », un
// silence lève le stylo. L'unité est l'interligne Seyès.

const LOOP = 0.86;
/** Hauteur de la boîte, en interlignes. Un grand « l » dépasse un peu. */
export const LOOP_BOX = 2.6;

export function loopWidth(word: ReadonlyArray<number>): number {
  return LOOP * (word.length + 0.7);
}

export function loopPath(word: ReadonlyArray<number>, base = LOOP_BOX): string {
  const steps = 18;
  const points: Array<string> = [];
  word.forEach((level, i) => {
    const h = 0.95 + 1.95 * Math.min(1, Math.max(0, level));
    const wide = LOOP * 0.24 + h * 0.07;
    for (let k = 0; k < steps; k += 1) {
      const a = (k / steps) * Math.PI * 2;
      const y = (h * (1 - Math.cos(a))) / 2;
      const x = LOOP * (i + 0.25 + k / steps) + wide * Math.sin(a) + y * 0.1;
      points.push(`${x.toFixed(3)} ${(base - y).toFixed(3)}`);
    }
  });
  const end = LOOP * (word.length + 0.25);
  points.push(`${end.toFixed(3)} ${base}`, `${(end + LOOP * 0.4).toFixed(3)} ${(base - 0.18).toFixed(3)}`);
  return `M${points.join("L")}`;
}

/** Découpe une suite de hauteurs en « mots » : un zéro lève le stylo. */
export function loopWords(levels: ReadonlyArray<number>): Array<Array<number>> {
  const words: Array<Array<number>> = [];
  let word: Array<number> = [];
  for (const level of levels) {
    if (level === 0 || word.length === 6) {
      if (word.length > 0) {
        words.push(word);
      }
      word = [];
    }
    if (level > 0) {
      word.push(level);
    }
  }
  return word.length > 0 ? [...words, word] : words;
}
