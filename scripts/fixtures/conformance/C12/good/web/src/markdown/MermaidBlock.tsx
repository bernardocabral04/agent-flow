export function MermaidBlock({ svg }: { svg: string }) {
  const url = URL.createObjectURL(new Blob([svg], { type: "image/svg+xml" }));
  return <img src={url} alt="Diagram" />;
}
