// A comment naming <img> is fine; the call below is not.
export function blobUrl(bytes: Blob): string {
  return URL.createObjectURL(bytes);
}
