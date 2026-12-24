import { useModel } from "../../api/useModel";

export function Home({ environment }: { environment: string }) {
  const model = useModel<{ title: string }>(environment, "home");
  return <p>{model?.title}</p>;
}
