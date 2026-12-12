// Interface translations. The catalogs (src/i18n/<language>.json) are put in front of this
// script as `I18N_MESSAGES = { en: {...}, ru: {...} }` by whoever builds the page.
//
// A message is a string with {name} placeholders, or, when it depends on a number, an object
// of plural forms chosen by the `count` parameter (Intl.PluralRules categories: one, few, many, other).
// Messages may contain HTML; parameter values are put in as given, so callers escape what needs it.
// A message missing from a catalog falls back to English, then to the key itself.
"use strict";

/** The interface language for a game language code: the catalog for the language and region
 * (zhTW -> zh-TW), else for the language (ruRU -> ru, esMX -> es), else English. */
function i18nLanguage(gameLang) {
  const g = String(gameLang || "");
  const has = (c) => Object.prototype.hasOwnProperty.call(I18N_MESSAGES, c);
  const full = g.slice(0, 2).toLowerCase() + "-" + g.slice(2).toUpperCase(), base = g.slice(0, 2).toLowerCase();
  return has(full) ? full : has(base) ? base : "en";
}

/** Returns t(key, params) for an interface language. */
function i18nTranslator(lang) {
  const catalogs = [I18N_MESSAGES[lang], I18N_MESSAGES.en].filter(Boolean);
  const plural = new Intl.PluralRules(lang);
  const missing = new Set();
  const t = (key, params) => {
    let msg;
    for (const c of catalogs) if (Object.prototype.hasOwnProperty.call(c, key)) { msg = c[key]; break; }
    if (msg === undefined) {
      if (!missing.has(key)) { missing.add(key); console.warn(`i18n: no message "${key}"`); }
      return key;
    }
    if (typeof msg === "object") {
      const n = params && params.count !== undefined ? +params.count : NaN;
      msg = (Number.isFinite(n) && msg[plural.select(n)]) || msg.other;
    }
    return params ? msg.replace(/\{(\w+)\}/g, (m, k) => (Object.prototype.hasOwnProperty.call(params, k) ? String(params[k]) : m)) : msg;
  };
  /** Whether a message exists, for texts that are worded by the game data unless a catalog has them. */
  t.has = (key) => catalogs.some((c) => Object.prototype.hasOwnProperty.call(c, key));
  return t;
}
