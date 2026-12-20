// "Hot Coffee" module: keeps the computer awake, and the screen on, until switched off.

import { t } from "../i18n";
import { element, renderers, save, state } from "../state";

export function initHotCoffee() {
  const enabled = element<HTMLInputElement>("hotcoffee-enabled");
  const display = element<HTMLInputElement>("hotcoffee-display");
  const status = element("hotcoffee-state");

  const coffee = () => state.config.hotCoffee;

  renderers.push(() => {
    const config = coffee();
    enabled.checked = config.enabled;
    display.checked = config.keepDisplay;
    if (state.hotCoffeeError && !config.enabled) {
      status.textContent = `${t("hotcoffee.failed")} (${state.hotCoffeeError})`;
    } else {
      status.textContent = config.enabled
        ? t(config.keepDisplay ? "hotcoffee.onDisplay" : "hotcoffee.onSystem")
        : t("hotcoffee.off");
    }
  });

  enabled.addEventListener("change", () => {
    coffee().enabled = enabled.checked;
    save();
  });
  display.addEventListener("change", () => {
    coffee().keepDisplay = display.checked;
    save();
  });
}
