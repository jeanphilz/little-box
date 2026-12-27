import { beforeEach, describe, expect, it } from "vitest";

import { entries, joinColon, setPlatform, soundName, t, tableName, translate } from "./i18n";

describe("i18n", () => {
  beforeEach(() => {
    document.body.innerHTML = "";
    setPlatform("");
    translate("en");
  });

  it("substitutes placeholders and resolves platform overrides", () => {
    expect(t("accents.moveUp", "French")).toBe("Move French up");

    setPlatform("windows");
    expect(t("disk.reveal")).toBe("Show in File Explorer");

    setPlatform("linux");
    expect(t("disk.reveal")).toBe("Show in the file manager");
    expect(t("tool.hotkeyHint")).toContain("Super");
    expect(t("tool.hotkeyHint")).not.toContain("Win");
  });

  it("falls back to English for unknown languages and sets RTL for Arabic", () => {
    translate("ar");
    expect(document.documentElement.lang).toBe("ar");
    expect(document.documentElement.dir).toBe("rtl");
    expect(t("nav.home")).toBe("الرئيسية");

    translate("fr");
    expect(document.documentElement.lang).toBe("fr");
    expect(document.documentElement.dir).toBe("ltr");
    expect(t("nav.home")).toBe("Accueil");

    translate("ja");
    expect(document.documentElement.lang).toBe("en");
    expect(document.documentElement.dir).toBe("ltr");
    expect(t("nav.home")).toBe("Home");
  });

  it("applies translations to data-i18n attributes in the DOM", () => {
    document.body.innerHTML = `
      <h1 data-i18n="nav.home"></h1>
      <input data-i18n-placeholder="launcher.placeholder" />
      <button data-i18n-label="tool.close"></button>
    `;

    translate("es");

    expect(document.querySelector("h1")?.textContent).toBe("Inicio");
    expect(document.querySelector("input")?.getAttribute("placeholder")).toBe(
      t("launcher.placeholder"),
    );
    const button = document.querySelector("button");
    expect(button?.getAttribute("aria-label")).toBe(t("tool.close"));
    expect(button?.title).toBe(t("tool.close"));
  });

  it("formats sound and accent table display names", () => {
    expect(soundName("thock")).toBe("Deep thock");
    expect(tableName("ext")).toBe("Extended Latin (like macOS)");
    expect(tableName("nordic")).toBe("Nordic languages");
    expect(tableName("fr")).toBe("French");
  });

  it("uses locale-appropriate colon spacing and localized launcher search hint", () => {
    translate("en");
    expect(joinColon("Keys tested", "0 / 104")).toBe("Keys tested: 0 / 104");
    expect(t("keytest.tested")).toBe("Keys tested:");
    expect(t("launcher.keys.search")).toBe("Enter search");

    translate("fr");
    expect(joinColon("Touches testées", "0 / 104")).toBe("Touches testées : 0 / 104");
    expect(t("keytest.tested")).toBe("Touches testées :");
    expect(t("launcher.keys.search")).toBe("Entrée chercher");
  });

  it("keeps the explanations short", () => {
    for (const language of ["en", "fr", "es", "pt", "ar"]) {
      translate(language);
      // Three lines at most in the narrowest column.
      for (const [key, text] of entries())
        expect(text.length, `${language} ${key}`).toBeLessThan(120);
    }
  });
});
