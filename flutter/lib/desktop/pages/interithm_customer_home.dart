// Interithm Remote Support: simplified customer home screen.
// Interithm modification of RustDesk (AGPL-3.0). See INTERITHM.md.
//
// Shown only in the customer edition (built-in option `interithm-edition`
// = `customer`, set by src/interithm.rs). The remote-desktop engine and the
// incoming-connection approval window are unchanged.

import 'dart:async';
import 'dart:convert';

import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_hbb/common.dart';
import 'package:flutter_hbb/models/platform_model.dart';

const Color kInterithmBlue = Color(0xFF1A9AD6);

bool? _isInterithmCustomer;

bool get isInterithmCustomer {
  _isInterithmCustomer ??=
      bind.mainGetBuildinOption(key: 'interithm-edition') == 'customer';
  return _isInterithmCustomer!;
}

/// Widgets for the top of the home page's left pane in the customer edition.
List<Widget> buildInterithmCustomerChildren(BuildContext context) =>
    [const InterithmCustomerPanel()];

/// Shows the setup-code screen until the service's device agent reports the
/// computer as registered, then the support screen.
class InterithmCustomerPanel extends StatefulWidget {
  const InterithmCustomerPanel({super.key});

  @override
  State<InterithmCustomerPanel> createState() => _InterithmCustomerPanelState();
}

class _InterithmCustomerPanelState extends State<InterithmCustomerPanel> {
  Map<String, dynamic> _status = {};
  Timer? _timer;
  final _code = TextEditingController();
  bool _submitted = false;

  @override
  void initState() {
    super.initState();
    _poll();
    _timer = Timer.periodic(const Duration(seconds: 2), (_) => _poll());
  }

  @override
  void dispose() {
    _timer?.cancel();
    _code.dispose();
    super.dispose();
  }

  Future<void> _poll() async {
    final raw = await bind.mainInterithmStatus();
    Map<String, dynamic> s = {};
    try {
      if (raw.isNotEmpty) s = jsonDecode(raw) as Map<String, dynamic>;
    } catch (_) {}
    if (!mounted) return;
    setState(() {
      _status = s;
      if (s['busy'] != true) _submitted = false;
    });
  }

  bool get _needsSetup =>
      _status['enabled'] == true && _status['enrolled'] != true;

  Future<void> _submit() async {
    final code = _code.text.trim();
    if (code.length < 12) return;
    setState(() {
      _submitted = true;
      _status['error'] = '';
    });
    await bind.mainInterithmEnroll(code: code);
    await _poll();
  }

  @override
  Widget build(BuildContext context) {
    return Column(
      children: _needsSetup
          ? _setupChildren(context)
          : _supportChildren(context, _status),
    );
  }

  List<Widget> _setupChildren(BuildContext context) {
    final textColor = Theme.of(context).textTheme.titleLarge?.color;
    final muted = textColor?.withOpacity(0.6);
    final busy = _submitted || _status['busy'] == true;
    final error = _errorText(_status['error']?.toString() ?? '');
    return [
      _logo(),
      Text('Set up remote support',
          style: TextStyle(
              fontSize: 15, fontWeight: FontWeight.w600, color: textColor)),
      Padding(
        padding: const EdgeInsets.fromLTRB(20, 10, 20, 12),
        child: Text(
            'Enter the setup code you received from Interithm. '
            'You only need to do this once on this computer.',
            textAlign: TextAlign.center,
            style: TextStyle(fontSize: 12.5, color: muted)),
      ),
      Padding(
        padding: const EdgeInsets.symmetric(horizontal: 20),
        child: TextField(
          controller: _code,
          enabled: !busy,
          textAlign: TextAlign.center,
          textCapitalization: TextCapitalization.characters,
          maxLength: 14,
          style: const TextStyle(
              fontSize: 20, fontWeight: FontWeight.w600, letterSpacing: 2),
          decoration: const InputDecoration(
              hintText: 'XXXX-XXXX-XXXX', counterText: ''),
          onSubmitted: (_) => _submit(),
        ),
      ),
      if (error != null)
        Padding(
          padding: const EdgeInsets.fromLTRB(20, 10, 20, 0),
          child: Text(error,
              textAlign: TextAlign.center,
              style: const TextStyle(fontSize: 12.5, color: Colors.redAccent)),
        ),
      Padding(
        padding: const EdgeInsets.fromLTRB(20, 14, 20, 8),
        child: SizedBox(
          width: double.infinity,
          height: 38,
          child: ElevatedButton(
            style: ElevatedButton.styleFrom(backgroundColor: kInterithmBlue),
            onPressed: busy ? null : _submit,
            child: Text(busy ? 'Registering…' : 'Register this computer',
                style: const TextStyle(color: Colors.white)),
          ),
        ),
      ),
      ..._contacts(muted),
    ];
  }
}

String? _errorText(String code) {
  switch (code) {
    case '':
      return null;
    case 'invalid_code':
      return 'That code is not correct. Please check it and try again.';
    case 'code_not_usable':
      return 'This code has expired or was already used. '
          'Please ask Interithm Support for a new code.';
    case 'rate_limited':
      return 'Too many attempts. Please wait 15 minutes and try again.';
    case 'network':
      return "Can't reach Interithm Support right now. "
          'Please check the internet connection and try again.';
    default:
      return 'Something went wrong. Please call Interithm Support.';
  }
}

Widget _logo() => Padding(
      padding: const EdgeInsets.fromLTRB(24, 20, 24, 4),
      child: Image.asset('assets/interithm_wordmark.png',
          height: 34,
          fit: BoxFit.contain,
          errorBuilder: (_, __, ___) => loadIcon(40)),
    );

List<Widget> _contacts(Color? muted) {
  final phone = bind.mainGetBuildinOption(key: 'interithm-support-phone');
  final email = bind.mainGetBuildinOption(key: 'interithm-support-email');
  if (phone.isEmpty && email.isEmpty) return [];
  return [
    Padding(
      padding: const EdgeInsets.fromLTRB(20, 10, 20, 4),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          if (phone.isNotEmpty) _contact(Icons.phone_outlined, phone, muted),
          if (email.isNotEmpty) _contact(Icons.mail_outline, email, muted),
        ],
      ),
    ),
  ];
}

List<Widget> _supportChildren(
    BuildContext context, Map<String, dynamic> status) {
  final textColor = Theme.of(context).textTheme.titleLarge?.color;
  final muted = textColor?.withOpacity(0.6);
  final businessName = (status['businessName'] ?? '').toString().trim();
  final turnedOff = status['enrolled'] == true && status['active'] != true;
  final phone = bind.mainGetBuildinOption(key: 'interithm-support-phone');
  final email = bind.mainGetBuildinOption(key: 'interithm-support-email');
  final serverId = gFFI.serverModel.serverId;

  return [
    _logo(),
    Text('Remote Support',
        style: TextStyle(
            fontSize: 15, fontWeight: FontWeight.w600, color: muted)),
    if (businessName.isNotEmpty)
      Padding(
        padding: const EdgeInsets.only(top: 6),
        child: Text(businessName,
            textAlign: TextAlign.center,
            style: TextStyle(fontSize: 13, color: textColor)),
      ),

    if (turnedOff)
      Container(
        margin: const EdgeInsets.fromLTRB(16, 12, 16, 0),
        padding: const EdgeInsets.all(10),
        decoration: BoxDecoration(
            color: Colors.orange.withOpacity(0.12),
            borderRadius: BorderRadius.circular(8)),
        child: Text(
            'Remote support is turned off for this computer. '
            'Please contact Interithm Support.',
            style: TextStyle(fontSize: 12.5, color: textColor)),
      ),

    if (status['apiUnreachable'] == true)
      Container(
        margin: const EdgeInsets.fromLTRB(16, 12, 16, 0),
        padding: const EdgeInsets.all(10),
        decoration: BoxDecoration(
            color: Colors.orange.withOpacity(0.12),
            borderRadius: BorderRadius.circular(8)),
        child: Text(
            "Can't reach Interithm Support. Please check this computer's "
            'internet connection. New support sessions cannot start '
            'until it is back.',
            style: TextStyle(fontSize: 12.5, color: textColor)),
      ),

    if ((status['sessionTechnician'] ?? '').toString().isNotEmpty)
      _sessionCard(status['sessionTechnician'].toString(),
          status['sessionConnected'] == true, textColor),

    // Support ID card
    Container(
      margin: const EdgeInsets.fromLTRB(16, 16, 16, 8),
      padding: const EdgeInsets.fromLTRB(16, 12, 8, 12),
      decoration: BoxDecoration(
        borderRadius: BorderRadius.circular(10),
        border: Border.all(color: kInterithmBlue.withOpacity(0.35)),
        color: kInterithmBlue.withOpacity(0.06),
      ),
      child: Row(
        children: [
          Expanded(
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                Text('Your support ID',
                    style: TextStyle(fontSize: 12, color: muted)),
                const SizedBox(height: 4),
                ValueListenableBuilder<TextEditingValue>(
                  valueListenable: serverId,
                  builder: (_, v, __) => SelectableText(v.text,
                      style: const TextStyle(
                          fontSize: 24,
                          fontWeight: FontWeight.w600,
                          letterSpacing: 1)),
                ),
              ],
            ),
          ),
          Tooltip(
            message: 'Copy ID',
            child: IconButton(
              icon: const Icon(Icons.copy_rounded, color: kInterithmBlue),
              onPressed: () {
                final id = serverId.text.replaceAll(' ', '');
                Clipboard.setData(ClipboardData(text: id));
                showToast('Copied');
              },
            ),
          ),
        ],
      ),
    ),

    // How to get support
    Padding(
      padding: const EdgeInsets.fromLTRB(20, 8, 20, 4),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          Text('How to get support',
              style: TextStyle(
                  fontSize: 13, fontWeight: FontWeight.w600, color: textColor)),
          const SizedBox(height: 6),
          _step('1', 'Call Interithm Support.', muted),
          _step('2', 'Tell us your support ID shown above.', muted),
          _step('3', 'Click Accept when asked, so we can help you.', muted),
          const SizedBox(height: 6),
          Text(
              'Nobody can see or control this computer until you click Accept. '
              'You can end support at any time.',
              style: TextStyle(fontSize: 11.5, color: muted)),
        ],
      ),
    ),

    // Contact
    if (phone.isNotEmpty || email.isNotEmpty)
      Padding(
        padding: const EdgeInsets.fromLTRB(20, 10, 20, 4),
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.start,
          children: [
            if (phone.isNotEmpty) _contact(Icons.phone_outlined, phone, muted),
            if (email.isNotEmpty) _contact(Icons.mail_outline, email, muted),
          ],
        ),
      ),
  ];
}

Widget _step(String n, String text, Color? color) => Padding(
      padding: const EdgeInsets.only(bottom: 4),
      child: Row(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          Container(
            width: 18,
            height: 18,
            alignment: Alignment.center,
            margin: const EdgeInsets.only(right: 8, top: 1),
            decoration: const BoxDecoration(
                color: kInterithmBlue, shape: BoxShape.circle),
            child: Text(n,
                style: const TextStyle(
                    color: Colors.white,
                    fontSize: 11,
                    fontWeight: FontWeight.w600)),
          ),
          Expanded(
              child: Text(text, style: TextStyle(fontSize: 12.5, color: color))),
        ],
      ),
    );

Widget _contact(IconData icon, String text, Color? color) => Padding(
      padding: const EdgeInsets.only(bottom: 4),
      child: Row(children: [
        Icon(icon, size: 15, color: kInterithmBlue),
        const SizedBox(width: 8),
        Flexible(
            child: SelectableText(text,
                style: TextStyle(fontSize: 12.5, color: color))),
      ]),
    );

/// Persistent support-session indicator with End Support (docs §7.6).
Widget _sessionCard(String technician, bool connected, Color? textColor) {
  final color = connected ? Colors.green : Colors.orange;
  return Container(
    margin: const EdgeInsets.fromLTRB(16, 12, 16, 0),
    padding: const EdgeInsets.fromLTRB(12, 10, 12, 10),
    decoration: BoxDecoration(
      color: color.withOpacity(0.10),
      border: Border.all(color: color.withOpacity(0.5)),
      borderRadius: BorderRadius.circular(10),
    ),
    child: Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        Row(children: [
          Icon(Icons.circle, size: 10, color: color),
          const SizedBox(width: 8),
          Expanded(
            child: Text(
                connected
                    ? 'Technician connected — $technician'
                    : 'Support session active — waiting for reconnection',
                style: TextStyle(
                    fontSize: 12.5,
                    fontWeight: FontWeight.w600,
                    color: textColor)),
          ),
        ]),
        if (!connected)
          Padding(
            padding: const EdgeInsets.only(top: 4, left: 18),
            child: Text(
                '$technician can reconnect without asking again until you end support.',
                style: TextStyle(fontSize: 11.5, color: textColor)),
          ),
        const SizedBox(height: 8),
        SizedBox(
          width: double.infinity,
          height: 32,
          child: OutlinedButton(
            style: OutlinedButton.styleFrom(foregroundColor: Colors.red),
            onPressed: () => bind.mainInterithmEndSession(),
            child: const Text('End Support'),
          ),
        ),
      ],
    ),
  );
}
