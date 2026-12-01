export interface WordChallenge {
  /** 0-based index into the mnemonic word array. */
  index: number;
  answer: string;
}

export function splitMnemonicWords(phrase: string): string[] {
  return phrase
    .trim()
    .split(/\s+/)
    .filter((word) => word.length > 0);
}

export function pickChallengeIndices(
  wordCount: number,
  count = 3,
  random: () => number = Math.random,
): number[] {
  const target = Math.min(count, wordCount);
  const picked = new Set<number>();
  while (picked.size < target) {
    const idx = Math.floor(random() * wordCount);
    if (idx >= 0 && idx < wordCount) {
      picked.add(idx);
    }
  }
  return Array.from(picked).sort((a, b) => a - b);
}

export function verifyChallengeWords(mnemonicWords: string[], challenges: WordChallenge[]): boolean {
  if (challenges.length === 0) return false;
  return challenges.every(({ index, answer }) => {
    const expected = mnemonicWords[index];
    if (!expected) return false;
    return answer.trim().toLowerCase() === expected.trim().toLowerCase();
  });
}
