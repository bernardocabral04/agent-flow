// An icon, never an <img>: lucideByName and URL.createObjectURL( are named here in a comment.
/* A block comment may name <img> too, and
   import { lucideByName } from "./lucideByName"; */
export function Icon({ name }: { name: string }) {
  return <svg data-icon={name} />;
}
