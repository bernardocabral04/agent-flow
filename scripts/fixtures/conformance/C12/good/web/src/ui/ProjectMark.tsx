// The Project mark: the only view code that draws an <img> of a Project's icon.
const loadLucide = () => import("./lucideByName.ts");

export function ProjectMark({ url }: { url: string }) {
  void loadLucide;
  return <img src={url} alt="" data-project-mark="image" />;
}
