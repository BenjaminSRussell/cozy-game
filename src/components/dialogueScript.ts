/** Characters revealed each second while a line types on. */
export const DIALOGUE_CHARS_PER_SECOND = 30;

/** One typewriter step. 1000/30 ms keeps the rate at 30 characters per second. */
export const DIALOGUE_CHAR_MS = 1000 / DIALOGUE_CHARS_PER_SECOND;

export const DIALOGUE_CONTINUE_CUE = 'Click to continue';

export const DIALOGUE_EXPRESSIONS = ['neutral', 'happy', 'surprised', 'sad'] as const;

export type DialogueExpression = (typeof DIALOGUE_EXPRESSIONS)[number];

/** Letter drawn on the expression marker. No portrait image is shipped. */
export const EXPRESSION_LETTER: Record<DialogueExpression, string> = {
  neutral: 'N',
  happy: 'H',
  surprised: '!',
  sad: 'S',
};

export const EXPRESSION_NAME: Record<DialogueExpression, string> = {
  neutral: 'Neutral',
  happy: 'Happy',
  surprised: 'Surprised',
  sad: 'Sad',
};

export interface DialogueOption {
  id: string;
  label: string;
}

/** One spoken line. Callers pass the copy. The box does not carry a story. */
export interface DialogueRequest {
  speaker: string;
  line: string;
  expression?: DialogueExpression;
  options?: readonly DialogueOption[];
  onContinue?: () => void;
  onSelectOption?: (option: DialogueOption) => void;
}

export interface DialogueBoxProps extends DialogueRequest {
  visible?: boolean;
}

// Typewriter reveal and press logic runs in Rust (crates/cozy-core/src/dialogue_script.rs).
export {
  dialogueCharsForElapsed,
  dialogueExpression,
  dialogueOptionLabel,
  dialoguePressResult,
  nextTypedCount,
  revealedDialogueText,
} from '../wasm/screen';
