export async function retry(job, tries) {
    let tried = 0;
    while (true) {
        try {
            return { ok: true, value: await job() };
        } catch (error) {
            tried += 1;
            if (tried > tries) {
                return { ok: false, error };
            }
        }
    }
}
