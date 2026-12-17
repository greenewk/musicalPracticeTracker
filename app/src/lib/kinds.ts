// Guesses for imported tags that are really techniques or concepts.
// Andante had one tag per entry, so the importer marks every title as a piece.
import type { Kind, TagSummary } from "./api";

const TECHNIQUE = /\b(slide|bottleneck|caged|scales?|arpeggios?|triads?|licks?|fingerpicking|fingerstyle|travis|picking|strum(ming)?|hammer[- ]?ons?|pull[- ]?offs?|bends?|vibrato|barre|chords?|inversions?|modes?|pentatonic|exercises?|etudes?|hanon|czerny|technique|drills?|metronome|tremolo|harmonics|rhythm|voicings?|walking bass|stride|boogie pattern)\b/i;
const CONCEPT = /\b(theory|practice|review|warm[- ]?up|ear training|sight[- ]?reading|improv(isation|ization)?|transcri(be|ption)|composition|songwriting|reading|learning|lesson|jam)\b/i;

export function suggestedKind(name: string): Kind | null {
  // "Deep River Blues + review" is a piece plus something else; leave it alone.
  if (/\+|\band\b|,/i.test(name)) return null;
  if (CONCEPT.test(name)) return "concept";
  if (TECHNIQUE.test(name)) return "technique";
  return null;
}

export function kindSuggestions(tags: TagSummary[]): { tag: TagSummary; kind: Kind }[] {
  return tags
    .filter((t) => t.kind === "piece" && !t.archived)
    .map((t) => ({ tag: t, kind: suggestedKind(t.name) }))
    .filter((x): x is { tag: TagSummary; kind: Kind } => x.kind !== null);
}
