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

/// The support screen. The computer registers itself on first start; until a
/// technician assigns it to a business, the screen asks the customer to tell
/// the support number to the Interithm support agent.
class InterithmCustomerPanel extends StatefulWidget {
  const InterithmCustomerPanel({super.key});

  @override
  State<InterithmCustomerPanel> createState() => _InterithmCustomerPanelState();
}

class _InterithmCustomerPanelState extends State<InterithmCustomerPanel> {
  Map<String, dynamic> _status = {};
  Timer? _timer;

  @override
  void initState() {
    super.initState();
    _poll();
    _timer = Timer.periodic(const Duration(seconds: 2), (_) => _poll());
  }

  @override
  void dispose() {
    _timer?.cancel();
    super.dispose();
  }

  Future<void> _poll() async {
    final raw = await bind.mainInterithmStatus();
    Map<String, dynamic> s = {};
    try {
      if (raw.isNotEmpty) s = jsonDecode(raw) as Map<String, dynamic>;
    } catch (_) {}
    if (!mounted) return;
    setState(() => _status = s);
  }

  @override
  Widget build(BuildContext context) =>
      Column(children: _supportChildren(context, _status));
}

Widget _logo() => Padding(
      padding: const EdgeInsets.fromLTRB(24, 20, 24, 4),
      child: Image.asset('assets/interithm_wordmark.png',
          height: 34,
          fit: BoxFit.contain,
          errorBuilder: (_, __, ___) => loadIcon(40)),
    );

List<Widget> _supportChildren(
    BuildContext context, Map<String, dynamic> status) {
  final textColor = Theme.of(context).textTheme.titleLarge?.color;
  final muted = textColor?.withOpacity(0.6);
  final businessName = (status['businessName'] ?? '').toString().trim();
  // Until a technician assigns it to a business (or before the first answer).
  final waiting = status['enabled'] == true && status['assigned'] != true;
  final turnedOff = !waiting && status['enrolled'] == true && status['active'] != true;
  final phone = bind.mainGetBuildinOption(key: 'interithm-support-phone');
  final email = bind.mainGetBuildinOption(key: 'interithm-support-email');
  final serverId = gFFI.serverModel.serverId;

  return [
    _logo(),
    Text('Remote Support',
        style: TextStyle(
            fontSize: 15, fontWeight: FontWeight.w600, color: muted)),
    if (businessName.isNotEmpty && !waiting)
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

    if (status['enabled'] == true && status['apiUnreachable'] == true)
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
        border: Border.all(
            color: kInterithmBlue.withOpacity(waiting ? 0.8 : 0.35),
            width: waiting ? 1.5 : 1),
        color: kInterithmBlue.withOpacity(0.06),
      ),
      child: Row(
        children: [
          Expanded(
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                Text('Your support number',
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
                if (waiting)
                  Padding(
                    padding: const EdgeInsets.only(top: 6),
                    child: Text(
                        'Tell this number to your Interithm support agent.',
                        style: TextStyle(
                            fontSize: 13,
                            fontWeight: FontWeight.w600,
                            color: textColor)),
                  ),
              ],
            ),
          ),
          Tooltip(
            message: 'Copy number',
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
          _step('2', 'Tell us your support number shown above.', muted),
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
