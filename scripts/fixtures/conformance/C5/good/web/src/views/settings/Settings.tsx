import { readTheme } from "../../store/theme";

export function Settings() {
  return <p>{readTheme()}</p>;
}
