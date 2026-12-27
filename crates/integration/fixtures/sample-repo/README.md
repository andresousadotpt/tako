# job-queue

A small queue that runs jobs one after the other, and tries a failed job again.

- `src/queue.js` keeps the jobs in order.
- `src/retry.js` runs one job, and tries again when it fails.
- `npm test` runs the tests.
