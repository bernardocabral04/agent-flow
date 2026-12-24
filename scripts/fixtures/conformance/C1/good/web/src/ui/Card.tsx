export function Card({ title }: { title: string }) {
  const note = `${title} (feed)`;
  return (
    <a className="card" href="#top">
      {note} &#123;
    </a>
  );
}
