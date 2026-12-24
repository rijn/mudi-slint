-- One read-only snapshot of GL's Multi-WAN settings and Ethernet port.
local json = require("luci.jsonc")
local cursor = require("uci").cursor()
local bus = require("ubus").connect()
local function get(object, args)
    if not bus then return {} end
    local ok, data = pcall(bus.call, bus, object, "status", args or {})
    return ok and data or {}
end
local result = {
    role = cursor:get("eth_ports_config_map", "wan", "mode"),
    mode = cursor:get("kmwan","global","enable") == "1" and cursor:get("kmwan","global","mode") or "off",
    metrics = {},
    oc_enabled = cursor:get("openclash","config","enable") == "1",
}
local ok, cfg = pcall(function()
    return assert(loadfile("/usr/lib/oui-httpd/rpc/kmwan"))().get_config({})
end)
if ok and type(cfg) == "table" then
    for _, v in ipairs(cfg.interfaces or {}) do
        if v.interface then result.metrics[v.interface] = tonumber(v.metric) end
    end
end
if not next(result.metrics) then
    for _, name in ipairs({"wan","wwan","modem_cpu","tethering","usbwan"}) do
        if cursor:get("kmwan",name,"disabled") ~= "1" then
            result.metrics[name] = tonumber(cursor:get("kmwan",name,"metric"))
        end
    end
end
if result.role == "wan" then
    local dev = get("network.device", {name="eth0"})
    if dev.present then result.link = dev.carrier end
    local wan = get("network.interface.wan")
    for _, route in ipairs(wan.route or {}) do
        if route.target == "0.0.0.0" and tonumber(route.mask) == 0 then
            result.gateway = route.nexthop
            break
        end
    end
    if result.link ~= true and bus then
        local valid, power = pcall(bus.call, bus, "lpm", "get_status", {})
        result.sleeping = valid and power and tonumber(power.phy_sleep) == 1 or false
    end
end
-- Only check a live rule when the stock LAN exit guard is configured.
local guard = cursor:get_all("network","ts_block_lan_leak") or {}
if guard[".type"] == "rule" and guard["in"] == "lan" and
    guard.priority == "5280" and guard.action == "blackhole" then
    local rules = io.popen("/sbin/ip -4 rule show pref 5280 2>/dev/null")
    if rules then
        for line in rules:lines() do
            if line:match("^5280:%s+from all iif br%-lan blackhole%s*$") then
                result.lan_guard = true
            end
        end
        rules:close()
    end
end
if bus then bus:close() end
io.write(json.stringify(result))
