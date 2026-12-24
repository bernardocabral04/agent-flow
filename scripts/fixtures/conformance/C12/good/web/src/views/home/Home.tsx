import { ProjectMark } from "../../ui/ProjectMark.tsx";

export function Home() {
  // A view draws the mark through ProjectMark, never an <img> of its own.
  return <ProjectMark url="x" />;
}
