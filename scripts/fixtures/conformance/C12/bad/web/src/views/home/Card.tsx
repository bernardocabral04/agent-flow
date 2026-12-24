export function Card({ url }: { url: string }) {
  return <p><img src={url} alt="" /></p>;
}
const lazyIcon = () => import("../../ui/lucideByName");
