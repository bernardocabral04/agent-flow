export function iconUrl(bytes: Blob): string {
  return URL.createObjectURL(bytes);
}
