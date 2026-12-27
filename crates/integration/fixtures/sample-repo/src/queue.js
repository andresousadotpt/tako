import { retry } from "./retry.js";

export class Queue {
    #jobs = [];

    push(job) {
        this.#jobs.push(job);
    }

    get size() {
        return this.#jobs.length;
    }

    async drain({ tries = 3 } = {}) {
        const results = [];
        while (this.#jobs.length > 0) {
            const job = this.#jobs.shift();
            results.push(await retry(job, tries));
        }
        return results;
    }
}
