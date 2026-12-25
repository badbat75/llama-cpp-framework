// The one download of generate-llama-ico.mjs, in a file of its own: its tests
// (fe/src/IconDownload.test.ts) have no sharp to load.

// Milliseconds before each new try.
const WAITS = [2_000, 6_000, 18_000];

// Milliseconds one try may take, its body included.
const TRY_LIMIT = 30_000;

const sleep = (ms) => new Promise((done) => setTimeout(done, ms));

// The SVG at `url`, tried again after a network error, a 429, a 5xx or an
// answer that is no SVG.
// `fetch` and `wait` (milliseconds) are the tests' to replace.
export async function download(url, { fetch = globalThis.fetch, wait = sleep } = {}) {
	for (let tries = 0; ; tries++) {
		let failure;
		let passing = true;
		try {
			const res = await fetch(url, { signal: AbortSignal.timeout(TRY_LIMIT) });
			if (res.ok) {
				// Inside the try: the connection can be lost during the body too.
				const text = await res.text();
				// The caller keeps the file: a foreign page would fail every later build.
				if (text.includes('<svg')) return text;
				failure = 'the answer has no <svg';
			} else {
				failure = res.status;
				passing = res.status === 429 || res.status >= 500;
			}
		} catch (e) {
			// Node's "fetch failed" has its reason in the cause.
			failure = e.cause?.message ? `${e.message}: ${e.cause.message}` : e.message;
		}
		if (!passing || tries === WAITS.length) {
			throw new Error(
				`download failed (${failure}) from ${url}\n` +
					'Fetch it by hand into resources/llama-brand-logo.svg, or fix the network, and re-run.'
			);
		}
		await wait(WAITS[tries]);
	}
}
