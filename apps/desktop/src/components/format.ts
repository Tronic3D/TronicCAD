import { TFunction } from "i18next";
import { isCommandError } from "../api/backend";

/** Formats an RFC 3339 timestamp according to the active language. */
export function formatDate(value: string, language: string): string {
  const date = new Date(value);
  if (Number.isNaN(date.getTime())) return value;
  return new Intl.DateTimeFormat(language, { dateStyle: "medium", timeStyle: "short" }).format(date);
}

/** Parameters of an error that carry text of another program as it came. */
const FOREIGN_PARAMS = ["detail", "message", "reason"];

/** The text of another program inside an error, if there is one worth translating. */
export function foreignPart(error: unknown): { param: string; text: string } | null {
  if (!isCommandError(error)) return null;
  for (const param of FOREIGN_PARAMS) {
    const text = error.params[param]?.trim();
    // Words, not only a number, a code or a path.
    if (text && /\p{L}{3,}(\s+\p{L}{2,})+/u.test(text) && !/^([A-Za-z]:)?[\\/]/.test(text)) {
      return { param, text };
    }
  }
  return null;
}

/** The error with one parameter replaced, as by its translation. */
export function withParam(error: unknown, param: string, value: string): unknown {
  if (!isCommandError(error)) return error;
  return { ...error, params: { ...error.params, [param]: value } };
}

/** Turns anything a backend call rejects with into text in the active language. */
export function errorMessage(t: TFunction, error: unknown): string {
  if (isCommandError(error)) {
    const key = `errors.${error.code}`;
    return t(key, { ...error.params, defaultValue: t("errors.unknown", { detail: error.code }) });
  }
  return t("errors.unknown", { detail: String(error) });
}

/** Whether an error from the backend is the one with this code. */
export function hasCode(error: unknown, code: string): boolean {
  return isCommandError(error) && error.code === code;
}
