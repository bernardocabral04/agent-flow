// The System / Dark / Light switch at the foot of the Sidebar (DESIGN
// "Themes"; BST-1). Each device remembers its own choice in the browser store
// (`store/theme.ts`, BST-1's one exception); System follows the device's
// appearance. Three toggle buttons in one group, each reachable by Tab and
// pressed with Enter or Space; the chosen one is pressed.

import { useState } from "react";
import { setTheme, storedTheme, type Theme } from "../store/theme";
import { Button } from "../ui/Button";
import { Icon, type IconName } from "../ui/Icon";

const CHOICES: readonly { theme: Theme; word: string; icon: IconName }[] = [
  { theme: "system", word: "System", icon: "monitor" },
  { theme: "dark", word: "Dark", icon: "moon" },
  { theme: "light", word: "Light", icon: "sun" },
];

export function ThemeSwitch() {
  const [chosen, setChosen] = useState<Theme>(storedTheme);
  return (
    // biome-ignore lint/a11y/useSemanticElements: a group of toggle buttons, not a form's fieldset
    <div className="theme-switch" role="group" aria-label="Theme" data-theme-switch="">
      {CHOICES.map(({ theme, word, icon }) => (
        <Button
          key={theme}
          variant="ghost"
          size="sm"
          className="theme-choice"
          pressed={chosen === theme}
          data-theme-choice={theme}
          onClick={() => {
            setTheme(theme);
            setChosen(theme);
          }}
        >
          <Icon name={icon} size="chip" />
          {word}
        </Button>
      ))}
    </div>
  );
}
