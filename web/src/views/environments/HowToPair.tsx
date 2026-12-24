// How this device pairs with an Environment (ADR 0034, pairing step 1;
// spec "Environments": a device that is not paired, or whose pairing lapsed,
// sees how to pair). Shown by the Environment list, the pairing page without a
// link, and an Environment this device must pair with again. Where the link
// cannot be opened on this device (the installed iPhone page opens every link
// in Safari), it is pasted on the pairing page, which it links to.

import { Link } from "../../router";

export function HowToPair({ hostname, paste = true }: { hostname?: string; paste?: boolean }) {
  return (
    <section className="env-how" data-pair-how="">
      <h2 className="env-h">How to pair</h2>
      <ol>
        <li>
          On {hostname ?? "the Environment's machine"}, run <code>agent-flow pair</code>. It prints
          a link that works once, for 10 minutes.
        </li>
        <li>
          Open that link on this device. Or, on a device already paired with it, choose "Pair
          another device" and scan its QR code.
          {paste ? (
            <span data-pair-paste-how="">
              {" "}
              In the page added to an iPhone's home screen, paste the link on{" "}
              <Link route={{ view: "pair" }}>the pairing page</Link> instead.
            </span>
          ) : null}
        </li>
        <li>Check the hostname, Environment and version it shows, name it, and pair.</li>
      </ol>
    </section>
  );
}
