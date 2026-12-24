-- Return names and numeric identifiers only. Never serialize private keys.
local uci = require("uci").cursor()
local peers = {}
uci:foreach("wireguard", "peers", function(s)
    local id = s[".name"]:match("^peer_(%d+)$")
    if id and s.group_id then
        peers[#peers + 1] = {id = id, name = s.name or s[".name"]}
    end
end)
local policy, count = nil, 0
uci:foreach("route_policy", "rule", function(s)
    count = count + 1
    if s.via_type == "wireguard" then
        policy = {id = s[".name"], current = s.peer_id, via = s.via, enabled = s.enabled == "1"}
    end
end)
if count ~= 1 then policy = nil end
io.write(require("cjson").encode({peers = peers, policy = policy}))
