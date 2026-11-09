// Test run of a data transformer script in the browser.
//
// The transform service (services/node.js/app.js) runs scripts as
//   const res = (() => { <script> })(); JSON.stringify(res);
// with the input available as the global `data`, inside an isolated V8 (isolated-vm). This mirrors that, but runs
// in the browser: the script can reach browser APIs here, which the service doesn't allow.

/** How the service wraps a script, shown in the editor */
export const SCRIPT_WRAPPER = 'const res = (() => {\n  <your script>\n})();\nJSON.stringify(res);'

export const DEFAULT_SCRIPT = `// Do something with 'data'
// NOTE: If used for data ingest, the result must be an array of objects: [ {}, ... ]

return data;`

export const DEFAULT_INPUT = `[
  {
    "temperature": 21.5
  }
]`

export type TransformResult = { ok: true; output: string } | { ok: false; error: string }

/**
 * Runs the script with the given JSON input.
 *
 * @returns The result as formatted JSON, or the error (invalid input, script error, result not JSON-serializable)
 */
export function runTransform(script: string, inputJson: string): TransformResult {
  let data: unknown
  try {
    data = JSON.parse(inputJson)
  } catch (error) {
    return { ok: false, error: `Invalid example input: ${String(error)}` }
  }

  try {
    const run = new Function('data', `const res = (() => {\n${script}\n})();\nreturn JSON.stringify(res);`)
    const resultJson: unknown = run(data)
    if (resultJson === undefined) {
      return { ok: false, error: 'The script returned nothing. It must end with a return statement.' }
    }
    // Same round trip as the service, so the output shows what is actually passed on
    return { ok: true, output: JSON.stringify(JSON.parse(resultJson as string), null, 2) }
  } catch (error) {
    return { ok: false, error: String(error) }
  }
}
