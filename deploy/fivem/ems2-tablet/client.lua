local visible = false

local function show(open)
    visible = open
    SetNuiFocus(open, open)
    SendNUIMessage({ type = 'ems2:visible', open = open })
end

RegisterCommand('ems2', function() show(not visible) end, false)
exports('Open', function() show(true) end)
RegisterNUICallback('close', function(_, cb)
    show(false)
    cb({ok = true})
end)

AddEventHandler('onClientResourceStop', function(resource)
    if resource == GetCurrentResourceName() and visible then
        SetNuiFocus(false, false)
    end
end)
