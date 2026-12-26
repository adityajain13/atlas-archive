// Drops and picks that arrive while an import is running. They wait here in the order they came, and the next one
// starts when the running import ends.
export class ImportQueue {
  private batches: string[][] = [];

  /** Adds a batch of paths to the end. An empty batch is not kept. */
  push(paths: string[]): void {
    if (paths.length > 0) this.batches.push(paths);
  }

  /** Takes the oldest batch, or undefined when none waits. */
  next(): string[] | undefined {
    return this.batches.shift();
  }

  get size(): number {
    return this.batches.length;
  }

  clear(): void {
    this.batches = [];
  }
}
