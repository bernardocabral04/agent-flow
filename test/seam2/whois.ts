// The stub whois socket for Seam 2 (ownership decision O13): tailscaled's
// LocalAPI whois on the unix socket a test instance's gate asks
// (`Instance::whois_socket`, `<state>/whois-stub.sock` by default). A port of
// Seam 1's `crates/cli/tests/seam1/support/whois.rs`, in TypeScript because
// Playwright cannot load the Rust one.
//
// It answers `GET /localapi/v0/whois?addr=<ip>` with the real answer's shape
// (`Node.StableID`, `Node.ComputedName`, `Node.Name`, `UserProfile.LoginName`)
// for a mapped IP, and 404 `no match for IP:port` otherwise, as tailscaled
// does. Every `addr` asked is kept, in order.
//
// The fixture maps ALLOWED_DEVICE (on the Allowed-device list) and
// UNLISTED_DEVICE (not on it), and its stand-in for `tailscale serve` adds
// what serve adds for ALLOWED_DEVICE (`serveHeaders`).

import { mkdirSync, rmSync } from "node:fs";
import { createServer, type Server } from "node:http";
import { dirname } from "node:path";

/** Bernardo's tailnet login here, made up, which the home's `allowed-login` holds: what `tailscale serve` stamps on his requests. */
export const BERNARDO_LOGIN = "Bernardo@example.com";
/** The login header `tailscale serve` adds. */
export const LOGIN_HEADER = "tailscale-user-login";
/** The device address `tailscale serve` forwards. */
export const FORWARDED_FOR = "x-forwarded-for";

/** One tailnet device, as whois names it and serve forwards it. */
export interface Device {
  /** The forwarded IP serve sets (`X-Forwarded-For`). */
  ip: string;
  /** Its StableID. */
  stableId: string;
  /** Its short name (`ComputedName`). */
  name: string;
}

/** The Mac: mapped by the stub and on the fixture's Allowed-device list. */
export const ALLOWED_DEVICE: Device = {
  ip: "100.100.100.1",
  stableId: "nTESTMAC0CNTRL",
  name: "test-mac",
};

/** A device with the Allowed login, mapped, but not on the Allowed-device list. */
export const UNLISTED_DEVICE: Device = {
  ip: "100.100.100.2",
  stableId: "nTESTBOX0CNTRL",
  name: "test-box",
};

/** The Allowed-device list's line for `device`, as the 403 names it. */
export function allowedLine(device: Device): string {
  return `${device.stableId} ${device.name}`;
}

/** What `tailscale serve` adds to a request from `device`. */
export function serveHeaders(device: Device): Record<string, string> {
  return { [LOGIN_HEADER]: BERNARDO_LOGIN, [FORWARDED_FOR]: device.ip };
}

/** A running stub. */
export interface WhoisStub {
  /** Maps `device`'s IP to it, replacing any earlier mapping. */
  set(device: Device): WhoisStub;
  /** Every `addr` asked so far, in order. */
  asked(): string[];
  /** Stops it and removes its socket. */
  close(): Promise<void>;
}

/** Listens on `path` (its folder created, a stale socket replaced). */
export async function startWhois(path: string): Promise<WhoisStub> {
  mkdirSync(dirname(path), { recursive: true });
  rmSync(path, { force: true });
  const devices = new Map<string, Device>();
  const asked: string[] = [];
  const server: Server = createServer((request, response) => {
    const url = new URL(request.url ?? "/", "http://local-tailscaled.sock");
    if (url.pathname !== "/localapi/v0/whois") {
      response.writeHead(404, { "content-type": "text/plain; charset=utf-8" });
      response.end("not found\n");
      return;
    }
    const addr = url.searchParams.get("addr") ?? "";
    asked.push(addr);
    const ip = ipOf(addr);
    const device = devices.get(ip);
    if (device === undefined) {
      response.writeHead(404, { "content-type": "text/plain; charset=utf-8" });
      response.end("no match for IP:port\n");
      return;
    }
    response.writeHead(200, { "content-type": "application/json" });
    response.end(JSON.stringify(whoisBody(ip, device)));
  });
  await new Promise<void>((resolve, reject) => {
    server.once("error", reject);
    server.listen(path, () => resolve());
  });
  const stub: WhoisStub = {
    set(device) {
      devices.set(device.ip, device);
      return stub;
    },
    asked: () => [...asked],
    close: () =>
      new Promise((resolve) => {
        server.closeAllConnections();
        server.close(() => {
          rmSync(path, { force: true });
          resolve();
        });
      }),
  };
  return stub;
}

/** tailscaled's whois answer for one device, as Bernardo's. */
function whoisBody(ip: string, device: Device): unknown {
  const bits = ip.includes(":") ? 128 : 32;
  return {
    Node: {
      ID: 1,
      StableID: device.stableId,
      Name: `${device.name}.tail-test.ts.net.`,
      ComputedName: device.name,
      Addresses: [`${ip}/${bits}`],
    },
    UserProfile: { ID: 1, LoginName: BERNARDO_LOGIN, DisplayName: "Bernardo Cabral" },
    CapMap: {},
  };
}

/** The IP of a whois `addr`: `1.2.3.4`, `1.2.3.4:1`, `[fd7a::1]:1` or `fd7a::1`. */
function ipOf(addr: string): string {
  if (addr.startsWith("[")) return addr.slice(1).split("]")[0] ?? "";
  if (addr.split(":").length === 2) return addr.split(":")[0] ?? "";
  return addr;
}
