import { ROUTES } from "../generated/routes";

export function Home() {
  const socket = new WebSocket("wss://box");
  const events = new EventSource("/events");
  fetch(ROUTES.model);
  return <p>{socket.url}{events.url}</p>;
}
