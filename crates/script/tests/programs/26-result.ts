// SPDX-License-Identifier: GPL-3.0-only
// Errors as values, with types.
type Result<T, E = string> = { ok: true; value: T } | { ok: false; error: E };
const ok = <T,>(value: T): Result<T, never> => ({ ok: true, value });
const fail = <E,>(error: E): Result<never, E> => ({ ok: false, error });

const parsePin = (text: string): Result<number[]> => {
  if (!/^\d{4,8}$/.test(text)) return fail(`"${text}" is no PIN`);
  return ok([...text].map(Number));
};
const chain = <T, U, E>(result: Result<T, E>, next: (value: T) => Result<U, E>): Result<U, E> => result.ok ? next(result.value) : result;

for (const text of ["1234", "12", "99999"]) {
  const result = chain(parsePin(text), digits => (new Set(digits).size === 1 ? fail("too simple") : ok(digits.reduce((a, b) => a + b))));
  console.log(result.ok ? result.value : result.error);
}
