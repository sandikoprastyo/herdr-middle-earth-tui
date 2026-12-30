// Claude Code status line: model and context use. The Herdr sidebar reads the "ctx N%" text.
let input = "";
process.stdin.on("data", (chunk) => (input += chunk));
process.stdin.on("end", () => {
  const { model, context_window: context } = JSON.parse(input);
  const used = context?.used_percentage;
  // Before the first reply there is no usage yet.
  console.log(used == null ? model.display_name : `${model.display_name} · ctx ${Math.round(used)}%`);
});
