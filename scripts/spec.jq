# Adapts openapi.json to what openapi-to-rust can express. Generic: names no endpoint.
def ref($n): {"$ref": "#/components/schemas/\($n)"};
def ops: .paths[][] | objects | select(.responses);
def body: .content["application/json"].schema;
def result: (.operationId[0:1] | ascii_upcase) + .operationId[1:] + "Result";
def ok: [.responses | to_entries[] | select(.key | startswith("2")) | .value | body | select(.)] | unique;
def plain_error: (.key | test("^[45]")) and ([.value.content[]?.schema] | unique) == [ref("ErrorResponse")];

# Variants are named after their value (Platform::Instagram), not Go's constant (Platform::PlatformInstagram).
walk(if type == "object" then del(."x-enum-varnames") else . end)
# Several success bodies: one untagged enum with a variant per body. Without it the method accepts a single status.
| reduce [ops | select(ok | length > 1)][] as $op (.; .components.schemas[$op | result] = {oneOf: ($op | ok)})
| (ops | select(ok | length > 1)) |= (ref(result) as $r
    | .responses |= with_entries(if (.key | startswith("2")) and (.value | body) then .value.content["application/json"].schema = $r else . end))
# One error entry for every status, listed or not: the status is in ApiError.status, and the body is always the JSON ErrorResponse.
| ops.responses |= (with_entries(select(plain_error | not))
    | .default //= {description: "Error", content: {"application/json": {schema: ref("ErrorResponse")}}})
