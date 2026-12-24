export class FeedState {
  #bad = false;
  #fade = 0;

  static holds(o: object): boolean {
    return #bad in o;
  }

  toggle(): void {
    this.#bad = !this.#bad;
    this.#fade += 1;
  }
}
