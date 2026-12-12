// Interithm Remote Support: technician edition sign-in, connect by support
// number, assigning new computers, and the Customers panel.
// Interithm modification of RustDesk (AGPL-3.0). See INTERITHM.md.
//
// Every connection from the technician edition needs a one-time ticket from
// the Interithm Support API. connect() calls interithmPrepareConnect() first:
// it signs in if needed, looks the support number up, offers to assign a new
// computer, asks the API for the ticket and leaves it for the login request.

import 'dart:convert';

import 'package:flutter/material.dart';
import 'package:flutter_hbb/common.dart';
import 'package:flutter_hbb/common/formatter/id_formatter.dart';
import 'package:flutter_hbb/models/platform_model.dart';
import 'package:get/get.dart';

const Color _blue = Color(0xFF1A9AD6);
const List<String> _products = ['StylePoint', 'FreideaPOS'];

bool? _isTech;

bool get isInterithmTechnician {
  _isTech ??=
      bind.mainGetBuildinOption(key: 'interithm-edition') == 'technician';
  return _isTech!;
}

/// Signed-in technician's name, '' when signed out. Drives the left panel.
final RxString interithmTechName = ''.obs;

void _refreshTechName() {
  try {
    final s = jsonDecode(bind.mainInterithmTechStatus()) as Map;
    interithmTechName.value =
        s['signedIn'] == true ? (s['displayName'] ?? '').toString() : '';
  } catch (_) {
    interithmTechName.value = '';
  }
}

class _Res {
  final int status;
  final dynamic body;
  _Res(this.status, this.body);
  bool get ok => status >= 200 && status < 300;
  String get code =>
      body is Map ? (body['error'] ?? '').toString() : '';
  String get message => _messageFor(this);
}

Future<_Res> _call(String method, String path, [Object? body]) async {
  final raw = await bind.mainInterithmTechCall(
      method: method, path: path, body: body == null ? '' : jsonEncode(body));
  return _parse(raw);
}

_Res _parse(String raw) {
  try {
    final v = jsonDecode(raw) as Map;
    final status = (v['status'] as num?)?.toInt() ?? 0;
    if (status == 401 &&
        v['body'] is Map &&
        v['body']['error'] == 'not_authenticated') {
      interithmTechName.value = '';
    }
    return _Res(status, v['body']);
  } catch (_) {
    return _Res(0, null);
  }
}

const Map<String, String> _messages = {
  'network': "Can't reach Interithm Support. Check this computer's internet connection.",
  'invalid_credentials': 'Incorrect e-mail or password.',
  'account_locked': 'Too many failed attempts. Try again in 15 minutes.',
  'invalid_code': 'That code is not correct. Check your authenticator app and try again.',
  'rate_limited': 'Too many requests. Please wait a moment.',
  'not_found': 'No computer with this support number. Check the number, and that Interithm Remote Support is open on the customer\'s computer.',
  'device_offline': 'This computer is offline. Ask the customer to open Interithm Remote Support and check their internet connection.',
  'device_inactive': 'Remote support is turned off for this computer or business (web portal).',
  'device_unassigned': 'Assign this computer to a business first.',
  'already_assigned': 'This computer was just assigned by someone else. Try again.',
  'business_inactive': 'This business is turned off (web portal).',
  'admin_only': 'Only administrators can do this (web portal).',
  'sessions_not_configured': 'Remote sessions are not configured on the server yet.',
  'mfa_required': 'Please sign in again.',
  'not_authenticated': 'Please sign in again.',
};

String _messageFor(_Res r) {
  if (r.status == 0) return _messages['network']!;
  if (r.body is Map && r.code == 'session_open' && r.body['message'] != null) {
    return r.body['message'].toString();
  }
  return _messages[r.code] ??
      (r.body is Map && r.body['message'] != null
          ? r.body['message'].toString()
          : 'Something went wrong (${r.status}).');
}

String _fmtId(String id) => formatID(id);

// ---------------------------------------------------------------- sign-in

/// Shows the sign-in dialog. True when signed in afterwards.
Future<bool> interithmSignIn(BuildContext context) async {
  final ok = await showDialog<bool>(
        context: context,
        barrierDismissible: false,
        builder: (_) => const _SignInDialog(),
      ) ??
      false;
  _refreshTechName();
  return ok;
}

Future<void> interithmSignOut() async {
  await bind.mainInterithmTechLogout();
  _refreshTechName();
}

class _SignInDialog extends StatefulWidget {
  const _SignInDialog();
  @override
  State<_SignInDialog> createState() => _SignInDialogState();
}

class _SignInDialogState extends State<_SignInDialog> {
  final _email = TextEditingController();
  final _password = TextEditingController();
  final _code = TextEditingController();
  bool _needCode = false;
  bool _busy = false;
  String? _error;

  @override
  void dispose() {
    _email.dispose();
    _password.dispose();
    _code.dispose();
    super.dispose();
  }

  Future<void> _submit() async {
    setState(() {
      _busy = true;
      _error = null;
    });
    try {
      if (!_needCode) {
        final r = _parse(await bind.mainInterithmTechLogin(
            email: _email.text.trim(), password: _password.text));
        if (!r.ok) {
          setState(() => _error = r.message);
          return;
        }
        _password.clear();
        final mfa = (r.body is Map ? r.body['mfa'] : '').toString();
        if (mfa == 'setup_required') {
          await bind.mainInterithmTechLogout();
          setState(() => _error =
              'Set up your authenticator app in the web portal first, then sign in here.');
          return;
        }
        if (mfa == 'required') {
          setState(() => _needCode = true);
          return;
        }
        if (mounted) Navigator.of(context).pop(true);
      } else {
        final r = await _call('POST', '/v1/auth/mfa', {'code': _code.text.trim()});
        if (!r.ok) {
          setState(() => _error = r.message);
          return;
        }
        if (mounted) Navigator.of(context).pop(true);
      }
    } finally {
      if (mounted) setState(() => _busy = false);
    }
  }

  @override
  Widget build(BuildContext context) {
    return AlertDialog(
      title: const Text('Sign in to Interithm Support'),
      content: SizedBox(
        width: 360,
        child: Column(
          mainAxisSize: MainAxisSize.min,
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: [
            if (!_needCode) ...[
              TextField(
                controller: _email,
                autofocus: true,
                decoration: const InputDecoration(labelText: 'E-mail'),
              ),
              const SizedBox(height: 8),
              TextField(
                controller: _password,
                obscureText: true,
                decoration: const InputDecoration(labelText: 'Password'),
                onSubmitted: (_) => _busy ? null : _submit(),
              ),
            ] else ...[
              const Text('Enter the 6-digit code from your authenticator app.'),
              const SizedBox(height: 8),
              TextField(
                controller: _code,
                autofocus: true,
                maxLength: 6,
                keyboardType: TextInputType.number,
                decoration: const InputDecoration(
                    labelText: 'Authenticator code', counterText: ''),
                onSubmitted: (_) => _busy ? null : _submit(),
              ),
            ],
            if (_error != null)
              Padding(
                padding: const EdgeInsets.only(top: 10),
                child: Text(_error!,
                    style: const TextStyle(color: Colors.redAccent, fontSize: 13)),
              ),
          ],
        ),
      ),
      actions: [
        TextButton(
          onPressed: _busy
              ? null
              : () async {
                  if (_needCode) await bind.mainInterithmTechLogout();
                  if (context.mounted) Navigator.of(context).pop(false);
                },
          child: const Text('Cancel'),
        ),
        ElevatedButton(
          onPressed: _busy ? null : _submit,
          child: Text(_busy
              ? 'Signing in…'
              : _needCode
                  ? 'Verify'
                  : 'Sign in'),
        ),
      ],
    );
  }
}

// ---------------------------------------------------------------- connect

/// A portal ticket for [id] that is still valid for a few seconds.
bool _hasFreshPortalTicket(String id) {
  final v = bind.mainGetLocalOption(key: 'interithm-ticket');
  final i = v.indexOf('|');
  if (i <= 0 || v.substring(0, i) != id) return false;
  try {
    final parts = v.substring(i + 1).split('.');
    final payload = utf8.decode(base64Url.decode(base64Url.normalize(parts[1])));
    final exp = (jsonDecode(payload)['exp'] as num).toInt();
    return exp > DateTime.now().millisecondsSinceEpoch ~/ 1000 + 5;
  } catch (_) {
    return false;
  }
}

void _useTicket(String id, Map body, {String? label}) {
  bind.mainSetLocalOption(
      key: 'interithm-ticket', value: '$id|${body['ticket']}');
  if (label != null && label.trim().isNotEmpty) {
    bind.mainSetPeerAlias(id: id, alias: label.trim());
  }
}

String _label(Map d) {
  final b = (d['businessName'] ?? '').toString();
  final n = (d['deviceName'] ?? '').toString();
  return b.isEmpty ? n : '$b · $n';
}

/// Called by connect() in the technician edition. Returns false to cancel.
Future<bool> interithmPrepareConnect(BuildContext context, String id) async {
  id = id.replaceAll(' ', '');
  if (_hasFreshPortalTicket(id)) return true; // came from the web portal
  if (!RegExp(r'^[0-9]{6,20}$').hasMatch(id)) {
    _showError(context, 'Enter the support number shown in the customer\'s app.');
    return false;
  }
  _refreshTechName();
  if (interithmTechName.value.isEmpty && !await interithmSignIn(context)) {
    return false;
  }
  if (!context.mounted) return false;

  var r = await _call('GET', '/v1/devices/by-support-id/$id');
  if (r.status == 401 && context.mounted && await interithmSignIn(context)) {
    r = await _call('GET', '/v1/devices/by-support-id/$id');
  }
  if (!r.ok) {
    if (context.mounted) _showError(context, r.message);
    return false;
  }
  var device = Map<String, dynamic>.from(r.body as Map);

  if (device['assigned'] != true) {
    if (!context.mounted) return false;
    final assigned = await showDialog<Map<String, dynamic>>(
      context: context,
      barrierDismissible: false,
      builder: (_) => _AssignDialog(device: device),
    );
    if (assigned == null) return false;
    device = assigned;
  }

  r = await _call('POST', '/v1/devices/${device['id']}/sessions');
  if (r.status == 409 && r.code == 'session_open') {
    // Our own active session: reconnect without a new Accept.
    final mine = await _call('GET',
        '/v1/sessions?deviceId=${device['id']}&open=true&limit=5');
    final me = await _call('GET', '/v1/me');
    if (mine.ok && me.ok && mine.body is List) {
      final myId = (me.body as Map)['id'];
      final s = (mine.body as List).cast<Map>().firstWhereOrNull(
          (s) => s['technicianId'] == myId && s['status'] == 'active');
      if (s != null) r = await _call('POST', '/v1/sessions/${s['id']}/reconnect');
    }
  }
  if (!r.ok) {
    if (context.mounted) _showError(context, r.message);
    return false;
  }
  _useTicket(id, r.body as Map, label: _label(device));
  return true;
}

void _showError(BuildContext context, String text) {
  showDialog(
    context: context,
    builder: (c) => AlertDialog(
      title: const Text('Interithm Support'),
      content: SizedBox(width: 360, child: Text(text)),
      actions: [
        ElevatedButton(
            onPressed: () => Navigator.of(c).pop(), child: const Text('OK')),
      ],
    ),
  );
}

// ---------------------------------------------------------------- assign

class _AssignDialog extends StatefulWidget {
  final Map<String, dynamic> device;
  const _AssignDialog({required this.device});
  @override
  State<_AssignDialog> createState() => _AssignDialogState();
}

class _AssignDialogState extends State<_AssignDialog> {
  bool _newBusiness = false;
  final _search = TextEditingController();
  final _newName = TextEditingController();
  late final TextEditingController _deviceName =
      TextEditingController(text: widget.device['deviceName']?.toString() ?? '');
  String _product = _products.first;
  List<Map> _businesses = [];
  String? _businessId;
  List<Map> _businessDevices = [];
  String? _replaces;
  bool _busy = false;
  String? _error;

  @override
  void initState() {
    super.initState();
    _loadBusinesses();
  }

  @override
  void dispose() {
    _search.dispose();
    _newName.dispose();
    _deviceName.dispose();
    super.dispose();
  }

  Future<void> _loadBusinesses() async {
    final q = Uri.encodeQueryComponent(_search.text.trim());
    final r = await _call('GET', '/v1/businesses${q.isEmpty ? '' : '?q=$q'}');
    if (!mounted) return;
    setState(() {
      _businesses = r.ok && r.body is List ? (r.body as List).cast<Map>() : [];
      if (!_businesses.any((b) => b['id'] == _businessId)) _businessId = null;
    });
  }

  Future<void> _selectBusiness(String? id) async {
    setState(() {
      _businessId = id;
      _replaces = null;
      _businessDevices = [];
    });
    if (id == null) return;
    final r = await _call('GET', '/v1/businesses/$id');
    if (!mounted || !r.ok) return;
    setState(() => _businessDevices =
        ((r.body as Map)['devices'] as List? ?? []).cast<Map>());
  }

  Future<void> _submit() async {
    setState(() {
      _busy = true;
      _error = null;
    });
    final name = _deviceName.text.trim();
    final body = <String, dynamic>{
      if (_newBusiness)
        'newBusiness': {'name': _newName.text.trim(), 'product': _product}
      else
        'businessId': _businessId,
      if (name.isNotEmpty && name != widget.device['deviceName']) 'deviceName': name,
      if (!_newBusiness && _replaces != null) 'replacesDeviceId': _replaces,
    };
    final r = await _call('POST', '/v1/devices/${widget.device['id']}/assign', body);
    if (!mounted) return;
    if (!r.ok) {
      setState(() {
        _busy = false;
        _error = r.message;
      });
      return;
    }
    final again = await _call(
        'GET', '/v1/devices/by-support-id/${widget.device['rustdeskId']}');
    if (!mounted) return;
    Navigator.of(context).pop(again.ok
        ? Map<String, dynamic>.from(again.body as Map)
        : {
            ...widget.device,
            'assigned': true,
            'deviceName': name.isEmpty ? widget.device['deviceName'] : name,
            'businessName': _newBusiness
                ? _newName.text.trim()
                : _businesses.firstWhereOrNull((b) => b['id'] == _businessId)?['name'],
          });
  }

  bool get _canSubmit =>
      !_busy &&
      (_newBusiness ? _newName.text.trim().isNotEmpty : _businessId != null);

  @override
  Widget build(BuildContext context) {
    final d = widget.device;
    final muted = Theme.of(context).textTheme.bodySmall?.color;
    return AlertDialog(
      title: const Text('New computer'),
      content: SizedBox(
        width: 420,
        child: SingleChildScrollView(
          child: Column(
            mainAxisSize: MainAxisSize.min,
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: [
              Text(
                  'Support number ${_fmtId(d['rustdeskId'].toString())} · ${d['deviceName']} · ${d['os']}',
                  style: const TextStyle(fontWeight: FontWeight.w600)),
              const SizedBox(height: 4),
              Text(
                  'This computer is not assigned to a business yet. Check the details with the customer, then choose the business.',
                  style: TextStyle(fontSize: 12.5, color: muted)),
              const SizedBox(height: 12),
              Row(children: [
                ChoiceChip(
                  label: const Text('Existing business'),
                  selected: !_newBusiness,
                  onSelected: (_) => setState(() => _newBusiness = false),
                ),
                const SizedBox(width: 8),
                ChoiceChip(
                  label: const Text('New business'),
                  selected: _newBusiness,
                  onSelected: (_) => setState(() => _newBusiness = true),
                ),
              ]),
              const SizedBox(height: 8),
              if (!_newBusiness) ...[
                TextField(
                  controller: _search,
                  decoration: const InputDecoration(
                      labelText: 'Find business', prefixIcon: Icon(Icons.search)),
                  onChanged: (_) => _loadBusinesses(),
                ),
                const SizedBox(height: 8),
                DropdownButtonFormField<String>(
                  value: _businessId,
                  isExpanded: true,
                  decoration: const InputDecoration(labelText: 'Business'),
                  items: _businesses
                      .map((b) => DropdownMenuItem<String>(
                          value: b['id'].toString(),
                          child: Text('${b['name']} (${b['product']})',
                              overflow: TextOverflow.ellipsis)))
                      .toList(),
                  onChanged: (v) => _selectBusiness(v),
                ),
                if (_businessDevices.isNotEmpty) ...[
                  const SizedBox(height: 8),
                  DropdownButtonFormField<String?>(
                    value: _replaces,
                    isExpanded: true,
                    decoration: const InputDecoration(
                        labelText: 'Replaces an existing computer?'),
                    items: [
                      const DropdownMenuItem<String?>(
                          value: null,
                          child: Text('No, this is an additional computer')),
                      ..._businessDevices.map((x) => DropdownMenuItem<String?>(
                          value: x['id'].toString(),
                          child: Text(
                              '${x['deviceName']} · ${_fmtId(x['rustdeskId'].toString())}',
                              overflow: TextOverflow.ellipsis))),
                    ],
                    onChanged: (v) => setState(() => _replaces = v),
                  ),
                ],
              ] else ...[
                TextField(
                  controller: _newName,
                  autofocus: true,
                  decoration: const InputDecoration(labelText: 'Business name'),
                  onChanged: (_) => setState(() {}),
                ),
                const SizedBox(height: 8),
                DropdownButtonFormField<String>(
                  value: _product,
                  decoration: const InputDecoration(labelText: 'POS product'),
                  items: _products
                      .map((p) => DropdownMenuItem(value: p, child: Text(p)))
                      .toList(),
                  onChanged: (v) => setState(() => _product = v ?? _product),
                ),
              ],
              const SizedBox(height: 8),
              TextField(
                controller: _deviceName,
                decoration: const InputDecoration(
                    labelText: 'Computer name', hintText: 'e.g. Front counter'),
              ),
              if (_error != null)
                Padding(
                  padding: const EdgeInsets.only(top: 10),
                  child: Text(_error!,
                      style: const TextStyle(color: Colors.redAccent, fontSize: 13)),
                ),
            ],
          ),
        ),
      ),
      actions: [
        TextButton(
            onPressed: _busy ? null : () => Navigator.of(context).pop(),
            child: const Text('Cancel')),
        ElevatedButton(
            onPressed: _canSubmit ? _submit : null,
            child: Text(_busy ? 'Assigning…' : 'Assign and connect')),
      ],
    );
  }
}

// ---------------------------------------------------------------- left panel

/// Left pane of the technician edition: who is signed in, and Customers.
class InterithmTechnicianPanel extends StatefulWidget {
  const InterithmTechnicianPanel({super.key});
  @override
  State<InterithmTechnicianPanel> createState() =>
      _InterithmTechnicianPanelState();
}

class _InterithmTechnicianPanelState extends State<InterithmTechnicianPanel> {
  @override
  void initState() {
    super.initState();
    _refreshTechName();
  }

  @override
  Widget build(BuildContext context) {
    final muted = Theme.of(context).textTheme.bodySmall?.color;
    return Obx(() {
      final name = interithmTechName.value;
      return Padding(
        padding: const EdgeInsets.fromLTRB(16, 16, 16, 8),
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: [
            if (name.isEmpty) ...[
              Text('Not signed in',
                  style: TextStyle(fontSize: 12.5, color: muted)),
              const SizedBox(height: 8),
              ElevatedButton(
                style: ElevatedButton.styleFrom(backgroundColor: _blue),
                onPressed: () => interithmSignIn(context),
                child: const Text('Sign in',
                    style: TextStyle(color: Colors.white)),
              ),
            ] else ...[
              Text('Signed in as', style: TextStyle(fontSize: 12, color: muted)),
              Text(name,
                  style: const TextStyle(
                      fontSize: 14, fontWeight: FontWeight.w600)),
              const SizedBox(height: 10),
              ElevatedButton.icon(
                style: ElevatedButton.styleFrom(backgroundColor: _blue),
                icon: const Icon(Icons.storefront_outlined,
                    size: 18, color: Colors.white),
                label: const Text('Customers',
                    style: TextStyle(color: Colors.white)),
                onPressed: () => showDialog(
                    context: context, builder: (_) => const _CustomersDialog()),
              ),
              const SizedBox(height: 6),
              TextButton(
                onPressed: () => interithmSignOut(),
                child: const Text('Sign out'),
              ),
            ],
            const SizedBox(height: 8),
            Text(
                'Type the support number the customer reads out, then click Connect.',
                style: TextStyle(fontSize: 11.5, color: muted)),
          ],
        ),
      );
    });
  }
}

// ---------------------------------------------------------------- customers

class _CustomersDialog extends StatefulWidget {
  const _CustomersDialog();
  @override
  State<_CustomersDialog> createState() => _CustomersDialogState();
}

class _CustomersDialogState extends State<_CustomersDialog> {
  final _q = TextEditingController();
  List<Map> _devices = [];
  List<Map> _new = [];
  bool _loading = false;
  String? _error;
  int _seq = 0;

  @override
  void initState() {
    super.initState();
    _load();
  }

  @override
  void dispose() {
    _q.dispose();
    super.dispose();
  }

  Future<void> _load() async {
    final seq = ++_seq;
    setState(() => _loading = true);
    final q = Uri.encodeQueryComponent(_q.text.trim());
    final qs = q.isEmpty ? '' : '&q=$q';
    final a = await _call('GET', '/v1/devices?sort=business$qs');
    final b = await _call('GET', '/v1/devices?unassigned=true$qs');
    if (!mounted || seq != _seq) return;
    setState(() {
      _loading = false;
      _error = a.ok ? null : a.message;
      _devices = a.ok && a.body is List ? (a.body as List).cast<Map>() : [];
      _new = b.ok && b.body is List ? (b.body as List).cast<Map>() : [];
    });
  }

  void _connect(Map d) {
    // This dialog closes first; sign-in/assign/error dialogs need a context that stays.
    final ctx = globalKey.currentState?.overlay?.context ?? context;
    Navigator.of(context).pop();
    connect(ctx, d['rustdeskId'].toString());
  }

  Future<void> _rename(Map d) async {
    final c = TextEditingController(text: d['deviceName'].toString());
    final name = await showDialog<String>(
      context: context,
      builder: (ctx) => AlertDialog(
        title: const Text('Rename computer'),
        content: SizedBox(
          width: 360,
          child: TextField(
            controller: c,
            autofocus: true,
            maxLength: 80,
            decoration: const InputDecoration(labelText: 'Computer name'),
            onSubmitted: (v) => Navigator.of(ctx).pop(v),
          ),
        ),
        actions: [
          TextButton(onPressed: () => Navigator.of(ctx).pop(), child: const Text('Cancel')),
          ElevatedButton(
              onPressed: () => Navigator.of(ctx).pop(c.text), child: const Text('Save')),
        ],
      ),
    );
    c.dispose();
    if (name == null || name.trim().isEmpty || name.trim() == d['deviceName']) return;
    final r = await _call('PATCH', '/v1/devices/${d['id']}', {'deviceName': name.trim()});
    if (!r.ok && mounted) _showError(context, r.message);
    _load();
  }

  Future<void> _editBusiness(String businessId) async {
    final r = await _call('GET', '/v1/businesses/$businessId');
    if (!mounted) return;
    if (!r.ok) {
      _showError(context, r.message);
      return;
    }
    final saved = await showDialog<bool>(
        context: context,
        builder: (_) => _BusinessDialog(business: Map<String, dynamic>.from(r.body as Map)));
    if (saved == true) _load();
  }

  Future<void> _assign(Map d) async {
    final done = await showDialog<Map<String, dynamic>>(
        context: context,
        barrierDismissible: false,
        builder: (_) => _AssignDialog(device: Map<String, dynamic>.from(d)));
    if (done != null) _load();
  }

  @override
  Widget build(BuildContext context) {
    final muted = Theme.of(context).textTheme.bodySmall?.color;
    return AlertDialog(
      title: Row(children: [
        const Expanded(child: Text('Customers')),
        IconButton(
            tooltip: 'Refresh', icon: const Icon(Icons.refresh), onPressed: _load),
      ]),
      content: SizedBox(
        width: 640,
        height: 480,
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: [
            TextField(
              controller: _q,
              autofocus: true,
              decoration: const InputDecoration(
                  prefixIcon: Icon(Icons.search),
                  hintText: 'Business, computer name or support number'),
              onChanged: (_) => _load(),
            ),
            if (_error != null)
              Padding(
                padding: const EdgeInsets.only(top: 8),
                child: Text(_error!, style: const TextStyle(color: Colors.redAccent)),
              ),
            const SizedBox(height: 8),
            Expanded(
              child: _loading && _devices.isEmpty && _new.isEmpty
                  ? const Center(child: CircularProgressIndicator())
                  : ListView(
                      children: [
                        if (_new.isNotEmpty) ...[
                          _header('New computers (not assigned)', muted),
                          ..._new.map((d) => _row(d, muted, isNew: true)),
                          const Divider(),
                        ],
                        ..._devices.map((d) => _row(d, muted)),
                        if (_devices.isEmpty && _new.isEmpty && !_loading)
                          Padding(
                            padding: const EdgeInsets.all(24),
                            child: Center(
                                child: Text('No computers found.',
                                    style: TextStyle(color: muted))),
                          ),
                      ],
                    ),
            ),
          ],
        ),
      ),
      actions: [
        TextButton(
            onPressed: () => Navigator.of(context).pop(), child: const Text('Close')),
      ],
    );
  }

  Widget _header(String text, Color? muted) => Padding(
        padding: const EdgeInsets.fromLTRB(4, 6, 4, 4),
        child: Text(text,
            style: TextStyle(fontSize: 12, fontWeight: FontWeight.w600, color: muted)),
      );

  Widget _row(Map d, Color? muted, {bool isNew = false}) {
    final online = d['online'] == true;
    final title = isNew
        ? d['deviceName'].toString()
        : '${d['businessName'] ?? ''} · ${d['deviceName']}';
    return ListTile(
      dense: true,
      leading: Icon(Icons.circle,
          size: 10, color: online ? Colors.green : Colors.grey),
      title: Text(title, overflow: TextOverflow.ellipsis),
      subtitle: Text(
          '${_fmtId(d['rustdeskId'].toString())} · ${d['os']}${online ? '' : ' · offline'}',
          style: TextStyle(fontSize: 12, color: muted)),
      trailing: Row(mainAxisSize: MainAxisSize.min, children: [
        if (isNew)
          TextButton(onPressed: () => _assign(d), child: const Text('Assign…'))
        else ...[
          IconButton(
              tooltip: 'Rename computer',
              icon: const Icon(Icons.edit_outlined, size: 18),
              onPressed: () => _rename(d)),
          IconButton(
              tooltip: 'Edit business',
              icon: const Icon(Icons.storefront_outlined, size: 18),
              onPressed: () => _editBusiness(d['businessId'].toString())),
          const SizedBox(width: 4),
          ElevatedButton(
              onPressed: online ? () => _connect(d) : null,
              child: const Text('Connect')),
        ],
      ]),
    );
  }
}

class _BusinessDialog extends StatefulWidget {
  final Map<String, dynamic> business;
  const _BusinessDialog({required this.business});
  @override
  State<_BusinessDialog> createState() => _BusinessDialogState();
}

class _BusinessDialogState extends State<_BusinessDialog> {
  late final _name = TextEditingController(text: _s('name'));
  late final _contactName = TextEditingController(text: _s('contactName'));
  late final _phone = TextEditingController(text: _s('contactPhone'));
  late final _email = TextEditingController(text: _s('contactEmail'));
  late String _product = _s('product').isEmpty ? _products.first : _s('product');
  bool _busy = false;
  String? _error;

  String _s(String k) => (widget.business[k] ?? '').toString();

  @override
  void dispose() {
    _name.dispose();
    _contactName.dispose();
    _phone.dispose();
    _email.dispose();
    super.dispose();
  }

  String? _orNull(TextEditingController c) =>
      c.text.trim().isEmpty ? null : c.text.trim();

  Future<void> _save() async {
    setState(() {
      _busy = true;
      _error = null;
    });
    final r = await _call('PATCH', '/v1/businesses/${widget.business['id']}', {
      'name': _name.text.trim(),
      'product': _product,
      'contactName': _orNull(_contactName),
      'contactPhone': _orNull(_phone),
      'contactEmail': _orNull(_email),
    });
    if (!mounted) return;
    if (r.ok) {
      Navigator.of(context).pop(true);
    } else {
      setState(() {
        _busy = false;
        _error = r.message;
      });
    }
  }

  @override
  Widget build(BuildContext context) {
    return AlertDialog(
      title: const Text('Edit business'),
      content: SizedBox(
        width: 400,
        child: SingleChildScrollView(
          child: Column(
            mainAxisSize: MainAxisSize.min,
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: [
              TextField(
                  controller: _name,
                  decoration: const InputDecoration(labelText: 'Business name')),
              DropdownButtonFormField<String>(
                value: _products.contains(_product) ? _product : _products.first,
                decoration: const InputDecoration(labelText: 'POS product'),
                items: _products
                    .map((p) => DropdownMenuItem(value: p, child: Text(p)))
                    .toList(),
                onChanged: (v) => setState(() => _product = v ?? _product),
              ),
              TextField(
                  controller: _contactName,
                  decoration: const InputDecoration(labelText: 'Contact name')),
              TextField(
                  controller: _phone,
                  decoration: const InputDecoration(labelText: 'Contact phone')),
              TextField(
                  controller: _email,
                  decoration: const InputDecoration(labelText: 'Contact e-mail')),
              if (_error != null)
                Padding(
                  padding: const EdgeInsets.only(top: 10),
                  child: Text(_error!,
                      style: const TextStyle(color: Colors.redAccent, fontSize: 13)),
                ),
            ],
          ),
        ),
      ),
      actions: [
        TextButton(
            onPressed: _busy ? null : () => Navigator.of(context).pop(false),
            child: const Text('Cancel')),
        ElevatedButton(
            onPressed: _busy || _name.text.trim().isEmpty ? null : _save,
            child: Text(_busy ? 'Saving…' : 'Save')),
      ],
    );
  }
}
