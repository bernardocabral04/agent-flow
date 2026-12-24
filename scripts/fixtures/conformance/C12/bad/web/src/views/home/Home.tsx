import { lucideByName } from "../../ui/lucideByName.ts";

export function Home({ url }: { url: string }) {
  return <img src={url} alt="" />;
}
