import { request } from "./client";

export async function subscribe(environment: string, vapidKey: Uint8Array) {
  const registration = await navigator.serviceWorker.register("/sw.js", {
    scope: `/push/${environment}/`,
  });
  const subscription = await registration.pushManager.subscribe({
    userVisibleOnly: true,
    applicationServerKey: vapidKey,
  });
  await request(environment, "push-settings", subscription.toJSON());
  return subscription;
}
