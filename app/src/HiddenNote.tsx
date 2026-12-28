// What stands where a page, or a part of one, is about nothing but abilities the user has hidden (see appearance.ts):
// a line saying so, and the button that opens the setting.

import { askForAppearance } from "./appearance";
import { appearanceText as text } from "./labels";

export function HiddenNote() {
  return (
    <div className="hidden-note">
      <p className="empty">{text.hiddenPage}</p>
      <button type="button" onClick={askForAppearance}>
        {text.hiddenOpen}
      </button>
    </div>
  );
}
