export type Translator = (key: string, fallback: string, vars?: Record<string, string | number>) => string;

export function createTranslator(dict: Record<string, string>): Translator {
  return (key, fallback, vars) => {
    let tpl = dict[key] ?? fallback;
    if (vars) {
      for (const [k, v] of Object.entries(vars)) {
        tpl = tpl.replaceAll(`{${k}}`, String(v));
      }
    }
    return tpl;
  };
}
