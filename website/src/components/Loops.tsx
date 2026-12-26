import { LOOP_BOX, loopPath, loopWidth, loopWords } from "@/loops";

/** La voix à l'encre. La taille suit l'interligne `--u` de la réglure. */
export function Loops({ levels }: { levels: readonly number[] }) {
  return loopWords(levels).map((word, i) => {
    const wide = loopWidth(word);
    return (
      <svg
        // Les boucles s'ajoutent à la fin : leur rang les identifie.
        key={i}
        className="loops"
        viewBox={`0 0 ${wide} ${LOOP_BOX}`}
        style={{ width: `calc(var(--u) * ${wide})` }}
        aria-hidden="true"
      >
        <path d={loopPath(word)} />
      </svg>
    );
  });
}
